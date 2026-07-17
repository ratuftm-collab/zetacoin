use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;

use zeta_block::{Transaction, TransactionInput, TransactionOutput};
use zeta_common::hash::Hash256;

use zeta_miner::block_template::TemplateTransaction;
use zeta_miner::config::MinerConfig;
use zeta_miner::events::{MemoryMiningEventPublisher, MiningEvent};
use zeta_miner::metrics::NoOpMiningMetrics;
use zeta_miner::{BlockSubmitter, ChainProvider, MinerBuilder, TransactionProvider};

struct TestTransactionProvider {
    transactions: Vec<TemplateTransaction>,
}

impl TransactionProvider for TestTransactionProvider {
    fn candidate_transactions(&self) -> Vec<TemplateTransaction> {
        self.transactions.clone()
    }
}

struct TestChainProvider {
    best_tip: Hash256,
    height: u64,
    next_bits: u32,
}

impl ChainProvider for TestChainProvider {
    fn best_tip(&self) -> Result<Hash256, zeta_miner::error::MinerError> {
        Ok(self.best_tip)
    }

    fn best_height(&self) -> Result<u64, zeta_miner::error::MinerError> {
        Ok(self.height)
    }

    fn next_difficulty_bits(&self) -> Result<u32, zeta_miner::error::MinerError> {
        Ok(self.next_bits)
    }
}

struct CaptureBlockSubmitter {
    blocks: Arc<Mutex<Vec<zeta_block::Block>>>,
}

impl BlockSubmitter for CaptureBlockSubmitter {
    fn submit_block(&self, block: zeta_block::Block) -> Result<(), zeta_miner::error::MinerError> {
        let mut guard = self.blocks.lock().unwrap();
        guard.push(block);
        Ok(())
    }
}

fn create_transaction(seed: u8) -> Transaction {
    let input = TransactionInput {
        prev_tx_hash: Hash256::from([seed; 32]),
        prev_output_index: 0,
        script: vec![seed],
    };
    let output = TransactionOutput {
        value: 1,
        recipient: Hash256::from([seed.wrapping_add(1); 32]),
        script: vec![seed.wrapping_add(2)],
    };
    Transaction::new(1, vec![input], vec![output], 0)
}

fn candidate_transaction(id: u8, fee: u64, fee_rate: u128) -> TemplateTransaction {
    TemplateTransaction::new(
        Hash256::from([id; 32]),
        create_transaction(id),
        fee,
        fee_rate,
        250,
        1000,
        1,
        HashSet::new(),
    )
}

#[test]
fn miner_start_stop_and_submit_block() {
    let provider = Arc::new(TestTransactionProvider {
        transactions: vec![candidate_transaction(1, 100, 1000)],
    });
    let chain_provider = Arc::new(TestChainProvider {
        best_tip: Hash256::from([0u8; 32]),
        height: 1,
        next_bits: 0x2100ffff,
    });
    let event_publisher = Arc::new(MemoryMiningEventPublisher::new());
    let submitted_blocks = Arc::new(Mutex::new(Vec::new()));
    let submitter = Arc::new(CaptureBlockSubmitter {
        blocks: submitted_blocks.clone(),
    });

    let config = MinerConfig {
        max_workers: 1,
        template_refresh: Duration::from_millis(100),
        ..MinerConfig::default()
    };

    let miner = MinerBuilder::new()
        .with_transaction_provider(provider)
        .with_chain_provider(chain_provider)
        .with_event_publisher(event_publisher.clone())
        .with_metrics(Arc::new(NoOpMiningMetrics))
        .with_block_submitter(submitter)
        .with_config(config)
        .build()
        .expect("miner should build successfully");

    miner.start().expect("miner should start");
    sleep(Duration::from_millis(200));
    miner.stop().expect("miner should stop");

    let events = event_publisher.events().expect("should read events");
    assert!(events.contains(&MiningEvent::MiningStarted));
    assert!(events.contains(&MiningEvent::MiningStopped));
    assert!(events
        .iter()
        .any(|event| matches!(event, MiningEvent::BlockSubmitted { .. })));
    assert!(!submitted_blocks.lock().unwrap().is_empty());
}

#[test]
fn miner_pause_resume_cycle() {
    let provider = Arc::new(TestTransactionProvider {
        transactions: vec![candidate_transaction(2, 10, 100)],
    });
    let chain_provider = Arc::new(TestChainProvider {
        best_tip: Hash256::from([0u8; 32]),
        height: 1,
        next_bits: 0x2100ffff,
    });
    let event_publisher = Arc::new(MemoryMiningEventPublisher::new());

    let config = MinerConfig {
        max_workers: 1,
        template_refresh: Duration::from_millis(100),
        ..MinerConfig::default()
    };

    let miner = MinerBuilder::new()
        .with_transaction_provider(provider)
        .with_chain_provider(chain_provider)
        .with_event_publisher(event_publisher.clone())
        .with_metrics(Arc::new(NoOpMiningMetrics))
        .with_config(config)
        .build()
        .expect("miner should build successfully");

    miner.start().expect("miner should start");
    miner.pause().expect("miner should pause");
    sleep(Duration::from_millis(50));
    miner.resume().expect("miner should resume");
    sleep(Duration::from_millis(100));
    miner.stop().expect("miner should stop");

    let events = event_publisher.events().expect("should read events");
    assert!(events.contains(&MiningEvent::MiningPaused));
    assert!(events.contains(&MiningEvent::MiningResumed));
    assert!(events.contains(&MiningEvent::MiningStarted));
    assert!(events.contains(&MiningEvent::MiningStopped));
}
