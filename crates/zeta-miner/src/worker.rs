use std::sync::{mpsc::Sender, Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use zeta_common::types::Timestamp;

use crate::block_template::BlockTemplate;
use crate::coinbase::CoinbaseBuilder;
use crate::events::MiningEventPublisher;
use crate::metrics::MiningMetrics;
use crate::pow::{HashEngine, MiningJob, MiningResult, ProofOfWork, StopSignal};
use crate::reward::RewardCalculator;
use crate::statistics::MiningStatistics;

/// A single mining worker thread.
pub struct MiningWorker {
    pub id: usize,
    pub template: Arc<RwLock<Option<BlockTemplate>>>,
    pub stop_signal: Arc<StopSignal>,
    pub pause_signal: Arc<StopSignal>,
    pub metrics: Arc<dyn MiningMetrics>,
    pub statistics: Arc<MiningStatistics>,
    pub event_publisher: Arc<dyn MiningEventPublisher>,
    pub result_sender: Sender<MiningResult>,
    pub reward_calculator: Arc<RewardCalculator>,
    pub coinbase_builder: Arc<CoinbaseBuilder>,
    pub block_version: u32,
}

impl MiningWorker {
    /// Spawn a new worker thread using the provided configuration.
    pub fn spawn(self, step: u32) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            let mut nonce = self.id as u32;
            let mut last_report = Instant::now();
            let mut local_hashes = 0u64;
            let mut current_job: Option<MiningJob> = None;

            self.event_publisher
                .publish(crate::events::MiningEvent::WorkerStarted { worker_id: self.id })
                .ok();
            self.metrics.record_worker_started(self.id);

            while !self.stop_signal.is_stopped() {
                if self.pause_signal.is_stopped() {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }

                let template = match self.template.read() {
                    Ok(guard) => guard.clone(),
                    Err(_) => break,
                };

                let template = if let Some(template) = template {
                    template
                } else {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };

                if current_job
                    .as_ref()
                    .map(|job| job.template.template_id != template.template_id)
                    .unwrap_or(true)
                {
                    current_job = match MiningJob::new(
                        template.clone(),
                        self.reward_calculator.clone(),
                        self.coinbase_builder.clone(),
                        self.block_version,
                        self.id as u32,
                    ) {
                        Ok(job) => Some(job),
                        Err(_) => break,
                    };
                }

                let job = if let Some(job) = &current_job {
                    job.clone()
                } else {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };

                let target_bits = job.base_block.header.difficulty;
                loop {
                    if self.stop_signal.is_stopped() || self.pause_signal.is_stopped() {
                        break;
                    }

                    let current_template = match self.template.read() {
                        Ok(guard) => guard.clone(),
                        Err(_) => break,
                    };

                    if current_template
                        .as_ref()
                        .map(|template| template.template_id != job.template.template_id)
                        .unwrap_or(false)
                    {
                        break;
                    }

                    let timestamp = Timestamp::now();
                    let candidate_header = job.header(nonce, timestamp);
                    let hash = HashEngine::hash_header(&candidate_header);
                    local_hashes = local_hashes.saturating_add(1);

                    if ProofOfWork::verify(&hash, target_bits) {
                        let found_block = job.build_candidate_block(nonce, timestamp);
                        let result = MiningResult {
                            block: found_block,
                            hash,
                            nonce,
                        };
                        let _ = self.result_sender.send(result);
                        self.event_publisher
                            .publish(crate::events::MiningEvent::BlockFound {
                                block_hash: hash,
                                nonce,
                            })
                            .ok();
                        self.statistics.record_block_found();
                        break;
                    }

                    nonce = nonce.wrapping_add(step);
                    if nonce == 0 {
                        break;
                    }

                    if last_report.elapsed() >= Duration::from_secs(1) {
                        self.statistics.update_hash_rate(local_hashes);
                        self.event_publisher
                            .publish(crate::events::MiningEvent::HashRateUpdated {
                                hash_rate: local_hashes,
                            })
                            .ok();
                        local_hashes = 0;
                        last_report = Instant::now();
                    }
                }
            }

            self.metrics.record_worker_stopped(self.id);
            self.event_publisher
                .publish(crate::events::MiningEvent::WorkerStopped { worker_id: self.id })
                .ok();
        })
    }
}
