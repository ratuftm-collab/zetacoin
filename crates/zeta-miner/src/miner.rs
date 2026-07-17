use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;

use zeta_block::Block;
use zeta_common::hash::Hash256;
use zeta_common::types::Timestamp;

use crate::block_template::{BlockTemplate, TemplateTransaction};
use crate::coinbase::CoinbaseBuilder;
use crate::config::MinerConfig;
use crate::difficulty::CompactTarget;
use crate::error::MinerError;
use crate::events::{MiningEvent, MiningEventPublisher};
use crate::metrics::MiningMetrics;
use crate::pow::{MiningResult, StopSignal};
use crate::reward::{HalvingSchedule, RewardCalculator};
use crate::scheduler::MiningScheduler;
use crate::statistics::MiningStatistics;
use crate::worker::MiningWorker;

/// Provides candidate transactions to the mining engine.
pub trait TransactionProvider: Send + Sync {
    /// Return candidate transactions for template assembly.
    fn candidate_transactions(&self) -> Vec<TemplateTransaction>;
}

/// Provides chain metadata for mining.
pub trait ChainProvider: Send + Sync {
    /// Return the best chain tip hash.
    fn best_tip(&self) -> Result<Hash256, MinerError>;

    /// Return the height of the best chain tip.
    fn best_height(&self) -> Result<u64, MinerError>;

    /// Return the compact difficulty bits for the next block.
    fn next_difficulty_bits(&self) -> Result<u32, MinerError>;
}

/// Submit mined blocks to the consensus layer.
pub trait BlockSubmitter: Send + Sync {
    /// Submit a newly mined block.
    fn submit_block(&self, block: Block) -> Result<(), MinerError>;
}

/// Mining engine entry point.
#[derive(Clone)]
pub struct Miner {
    config: MinerConfig,
    provider: Arc<dyn TransactionProvider>,
    chain_provider: Arc<dyn ChainProvider>,
    event_publisher: Arc<dyn MiningEventPublisher>,
    metrics: Arc<dyn MiningMetrics>,
    statistics: Arc<MiningStatistics>,
    block_submitter: Option<Arc<dyn BlockSubmitter>>,
    state: Arc<MinerState>,
}

struct MinerState {
    template: Arc<RwLock<Option<BlockTemplate>>>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    result_worker: Mutex<Option<JoinHandle<()>>>,
    scheduler_handle: Mutex<Option<JoinHandle<()>>>,
    stop_signal: StopSignal,
    pause_signal: StopSignal,
    scheduler: Mutex<MiningScheduler>,
}

impl Miner {
    /// Create a builder for a mining engine.
    pub fn builder() -> MinerBuilder {
        MinerBuilder::new()
    }

    /// Start mining.
    pub fn start(&self) -> Result<(), MinerError> {
        let mut workers =
            self.state.workers.lock().map_err(|e| {
                MinerError::InternalError(format!("worker list lock poisoned: {}", e))
            })?;

        if !workers.is_empty() {
            return Ok(());
        }

        self.state.stop_signal.reset();
        self.state.pause_signal.reset();
        self.update_template()?;
        let thread_count = self.config.max_workers.max(1);
        let (result_sender, result_receiver) = mpsc::channel::<MiningResult>();

        let block_submitter = self.block_submitter.clone();
        let event_publisher = self.event_publisher.clone();
        let statistics = self.statistics.clone();

        let result_handle = std::thread::spawn(move || {
            while let Ok(result) = result_receiver.recv() {
                if let Some(submitter) = &block_submitter {
                    let _ = submitter.submit_block(result.block.clone());
                }
                let _ = event_publisher.publish(MiningEvent::BlockSubmitted {
                    block_hash: Miner::block_hash(&result.block),
                });
                statistics.record_block_found();
            }
        });

        *self.state.result_worker.lock().map_err(|e| {
            MinerError::InternalError(format!("result worker lock poisoned: {}", e))
        })? = Some(result_handle);

        let scheduler_handle = {
            let miner = self.clone();
            std::thread::spawn(move || {
                while !miner.state.stop_signal.is_stopped() {
                    let _ = miner.update_template();
                    std::thread::sleep(Duration::from_secs(1));
                }
            })
        };

        *self.state.scheduler_handle.lock().map_err(|e| {
            MinerError::InternalError(format!("scheduler handle lock poisoned: {}", e))
        })? = Some(scheduler_handle);

        for id in 0..thread_count {
            let worker_template = self.state.template.clone();
            let worker = MiningWorker {
                id,
                template: worker_template.clone(),
                stop_signal: Arc::new(self.state.stop_signal.clone()),
                pause_signal: Arc::new(self.state.pause_signal.clone()),
                metrics: self.metrics.clone(),
                statistics: self.statistics.clone(),
                event_publisher: self.event_publisher.clone(),
                result_sender: result_sender.clone(),
                reward_calculator: Arc::new(RewardCalculator::new(Box::new(HalvingSchedule::new(
                    50_0000_0000,
                    210_000,
                )))),
                coinbase_builder: Arc::new(CoinbaseBuilder::new(
                    self.config.coinbase_recipient,
                    self.config.coinbase_script.clone(),
                )),
                block_version: self.config.block_version,
            };
            let handle = worker.spawn(thread_count as u32);
            workers.push(handle);
        }

        self.event_publisher
            .publish(MiningEvent::MiningStarted)
            .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
        Ok(())
    }

    /// Stop mining and wait for workers to exit.
    pub fn stop(&self) -> Result<(), MinerError> {
        self.state.stop_signal.stop();
        if let Some(handle) = self
            .state
            .scheduler_handle
            .lock()
            .map_err(|e| {
                MinerError::InternalError(format!("scheduler handle lock poisoned: {}", e))
            })?
            .take()
        {
            let _ = handle.join();
        }

        let mut workers =
            self.state.workers.lock().map_err(|e| {
                MinerError::InternalError(format!("worker list lock poisoned: {}", e))
            })?;
        while let Some(handle) = workers.pop() {
            let _ = handle.join();
        }
        if let Some(handle) = self
            .state
            .result_worker
            .lock()
            .map_err(|e| MinerError::InternalError(format!("result worker lock poisoned: {}", e)))?
            .take()
        {
            let _ = handle.join();
        }
        self.event_publisher
            .publish(MiningEvent::MiningStopped)
            .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
        Ok(())
    }

    /// Pause mining.
    pub fn pause(&self) -> Result<(), MinerError> {
        self.state.pause_signal.stop();
        self.event_publisher
            .publish(MiningEvent::MiningPaused)
            .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
        Ok(())
    }

    /// Resume mining.
    pub fn resume(&self) -> Result<(), MinerError> {
        self.state.pause_signal.reset();
        self.event_publisher
            .publish(MiningEvent::MiningResumed)
            .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
        Ok(())
    }

    /// Submit a block to the configured chain submitter.
    pub fn submit_block(&self, block: Block) -> Result<(), MinerError> {
        if let Some(submitter) = &self.block_submitter {
            submitter.submit_block(block.clone())?;
        }
        self.event_publisher
            .publish(MiningEvent::BlockSubmitted {
                block_hash: Self::block_hash(&block),
            })
            .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
        Ok(())
    }

    /// Submit a work share for validation.
    pub fn submit_share(&self, nonce: u32, hash: Hash256) -> Result<(), MinerError> {
        let template = self
            .state
            .template
            .read()
            .map_err(|e| MinerError::InternalError(format!("template lock poisoned: {}", e)))?;
        let template = template.as_ref().ok_or(MinerError::NoTemplate)?;
        let proof_target = CompactTarget(template.difficulty_bits);
        if proof_target.is_valid_hash(&hash) {
            self.event_publisher
                .publish(MiningEvent::ShareFound { hash, nonce })
                .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
            self.statistics.record_share_accepted();
            Ok(())
        } else {
            self.event_publisher
                .publish(MiningEvent::ShareRejected { hash, nonce })
                .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
            self.statistics.record_share_rejected();
            Err(MinerError::ShareRejected(
                "hash does not meet target".into(),
            ))
        }
    }

    /// Update the current block template from the transaction provider and chain state.
    pub fn update_template(&self) -> Result<(), MinerError> {
        let prev_hash = self.chain_provider.best_tip()?;
        let height = self.chain_provider.best_height()?;
        let difficulty_bits = self.chain_provider.next_difficulty_bits()?;
        let mut scheduler =
            self.state.scheduler.lock().map_err(|e| {
                MinerError::InternalError(format!("scheduler lock poisoned: {}", e))
            })?;

        if scheduler.should_refresh() {
            scheduler.refresh();
            self.statistics.record_template_rebuild();
        }

        let candidate_transactions = self.provider.candidate_transactions();
        let template = BlockTemplate::new(
            prev_hash,
            difficulty_bits,
            height,
            Timestamp::now(),
            candidate_transactions,
            self.config.clone(),
        )?;

        *self
            .state
            .template
            .write()
            .map_err(|e| MinerError::InternalError(format!("template lock poisoned: {}", e)))? =
            Some(template.clone());

        self.event_publisher
            .publish(MiningEvent::NewBlockTemplate {
                template_hash: template.prev_hash,
                height,
            })
            .map_err(|e| MinerError::EventPublishFailure(e.to_string()))?;
        Ok(())
    }

    /// Return the current hash rate estimate.
    pub fn hash_rate(&self) -> u64 {
        self.statistics.snapshot().current_hash_rate
    }

    /// Return the number of worker threads currently configured.
    pub fn worker_count(&self) -> usize {
        self.config.max_workers.max(1)
    }

    fn block_hash(block: &Block) -> Hash256 {
        let header = &block.header;
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&header.version.to_be_bytes());
        buffer.extend_from_slice(header.prev_hash.as_bytes());
        buffer.extend_from_slice(header.merkle_root.as_bytes());
        buffer.extend_from_slice(&header.timestamp.as_secs().to_be_bytes());
        buffer.extend_from_slice(&header.difficulty.to_be_bytes());
        buffer.extend_from_slice(&header.nonce.to_be_bytes());
        zeta_crypto::hash::Hash::digest(&buffer).to_zeta_hash()
    }
}

/// Builder for a mining engine.
pub struct MinerBuilder {
    config: MinerConfig,
    provider: Option<Arc<dyn TransactionProvider>>,
    chain_provider: Option<Arc<dyn ChainProvider>>,
    event_publisher: Option<Arc<dyn MiningEventPublisher>>,
    metrics: Option<Arc<dyn MiningMetrics>>,
    block_submitter: Option<Arc<dyn BlockSubmitter>>,
}

impl MinerBuilder {
    /// Create a new miner builder.
    pub fn new() -> Self {
        Self {
            config: MinerConfig::default(),
            provider: None,
            chain_provider: None,
            event_publisher: None,
            metrics: None,
            block_submitter: None,
        }
    }

    /// Set the configuration for the miner.
    pub fn with_config(mut self, config: MinerConfig) -> Self {
        self.config = config;
        self
    }

    /// Set the transaction provider.
    pub fn with_transaction_provider(mut self, provider: Arc<dyn TransactionProvider>) -> Self {
        self.provider = Some(provider);
        self
    }

    /// Set the chain provider.
    pub fn with_chain_provider(mut self, provider: Arc<dyn ChainProvider>) -> Self {
        self.chain_provider = Some(provider);
        self
    }

    /// Set the event publisher.
    pub fn with_event_publisher(mut self, publisher: Arc<dyn MiningEventPublisher>) -> Self {
        self.event_publisher = Some(publisher);
        self
    }

    /// Set an optional block submitter.
    pub fn with_block_submitter(mut self, submitter: Arc<dyn BlockSubmitter>) -> Self {
        self.block_submitter = Some(submitter);
        self
    }

    /// Set the metrics collector.
    pub fn with_metrics(mut self, metrics: Arc<dyn MiningMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Build the mining engine.
    pub fn build(self) -> Result<Miner, MinerError> {
        let provider = self.provider.ok_or_else(|| {
            MinerError::InvalidConfiguration("transaction provider is required".into())
        })?;
        let chain_provider = self
            .chain_provider
            .ok_or_else(|| MinerError::InvalidConfiguration("chain provider is required".into()))?;
        let event_publisher = self
            .event_publisher
            .unwrap_or_else(|| Arc::new(crate::events::MemoryMiningEventPublisher::new()));
        let metrics = self
            .metrics
            .unwrap_or_else(|| Arc::new(crate::metrics::NoOpMiningMetrics));

        let state = MinerState {
            template: Arc::new(RwLock::new(None)),
            workers: Mutex::new(Vec::new()),
            result_worker: Mutex::new(None),
            scheduler_handle: Mutex::new(None),
            stop_signal: StopSignal::new(),
            pause_signal: StopSignal::new(),
            scheduler: Mutex::new(MiningScheduler::new(self.config.template_refresh)),
        };

        Ok(Miner {
            config: self.config,
            provider,
            chain_provider,
            event_publisher,
            metrics,
            statistics: Arc::new(MiningStatistics::new()),
            block_submitter: self.block_submitter,
            state: Arc::new(state),
        })
    }
}

impl Default for MinerBuilder {
    fn default() -> Self {
        Self::new()
    }
}
