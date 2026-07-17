use std::collections::{HashMap, HashSet};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use zeta_block::Transaction;
use zeta_common::hash::Hash256;
use zeta_common::types::Timestamp;
use zeta_common::types::TransactionId;

use crate::config::MinerConfig;
use crate::error::MinerError;

/// Candidate transaction for a block template.
#[derive(Clone, Debug)]
pub struct TemplateTransaction {
    /// Transaction identifier.
    pub txid: TransactionId,
    /// Transaction payload.
    pub transaction: Transaction,
    /// Total fee paid by the transaction.
    pub fee: u64,
    /// Fee rate in satoshis per thousand bytes.
    pub fee_rate: u128,
    /// Estimated transaction size in bytes.
    pub size: usize,
    /// Estimated transaction weight.
    pub weight: usize,
    /// Estimated signature operations within the transaction.
    pub sigops: usize,
    /// Direct parent transactions inside the candidate set.
    pub parents: HashSet<TransactionId>,
}

impl TemplateTransaction {
    /// Create a new template candidate.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        txid: TransactionId,
        transaction: Transaction,
        fee: u64,
        fee_rate: u128,
        size: usize,
        weight: usize,
        sigops: usize,
        parents: HashSet<TransactionId>,
    ) -> Self {
        Self {
            txid,
            transaction,
            fee,
            fee_rate,
            size,
            weight,
            sigops,
            parents,
        }
    }

    /// Estimate a conservative sigops count for a transaction.
    pub fn estimate_sigops(transaction: &Transaction) -> usize {
        transaction.inputs.len() + transaction.outputs.len()
    }
}

/// Metadata produced by the template selection engine.
#[derive(Clone, Debug, Default)]
pub struct TemplateMetadata {
    /// Total fees committed to the template.
    pub total_fees: u64,
    /// Element count of selected transactions.
    pub selected_transactions: usize,
    /// Total weight of selected transactions.
    pub total_weight: usize,
    /// Total size of selected transactions.
    pub total_size: usize,
    /// Estimated sigops in the template.
    pub total_sigops: usize,
}

impl fmt::Display for TemplateMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TemplateMetadata(fees={}, size={}, weight={}, sigops={}, tx_count={})",
            self.total_fees,
            self.total_size,
            self.total_weight,
            self.total_sigops,
            self.selected_transactions
        )
    }
}

/// Statistics collected during template creation.
#[derive(Clone, Debug, Default)]
pub struct TemplateStatistics {
    /// Number of candidate transactions examined.
    pub candidate_count: usize,
    /// Number of transactions included in the template.
    pub included_count: usize,
    /// Number of transactions skipped due to policy or limits.
    pub skipped_count: usize,
}

/// A mined block candidate.
#[derive(Clone, Debug)]
pub struct BlockTemplate {
    /// Unique template identifier.
    pub template_id: u64,
    /// Previous block hash.
    pub prev_hash: Hash256,
    /// Compact difficulty bits for this template.
    pub difficulty_bits: u32,
    /// Block height for the candidate template.
    pub height: u64,
    /// Unix timestamp for the candidate block.
    pub timestamp: Timestamp,
    /// Coinbase commitment script.
    pub coinbase_script: Vec<u8>,
    /// Sorted transaction set for the block.
    pub transactions: Vec<TemplateTransaction>,
    /// Metadata summarizing the template.
    pub metadata: TemplateMetadata,
    /// Statistics from template construction.
    pub statistics: TemplateStatistics,
}

impl BlockTemplate {
    /// Construct a new block template from input parameters.
    pub fn new(
        prev_hash: Hash256,
        difficulty_bits: u32,
        height: u64,
        timestamp: Timestamp,
        transactions: Vec<TemplateTransaction>,
        config: MinerConfig,
    ) -> Result<Self, MinerError> {
        BlockTemplateBuilder::new(config.clone())
            .with_prev_hash(prev_hash)
            .with_difficulty_bits(difficulty_bits)
            .with_height(height)
            .with_timestamp(timestamp)
            .with_transactions(transactions)
            .with_coinbase_script(config.coinbase_script.clone())
            .build()
    }

    /// Validate the template against the provided miner configuration.
    pub fn validate(&self, config: &MinerConfig) -> Result<(), MinerError> {
        if self.metadata.total_size > config.max_block_size_bytes {
            return Err(MinerError::TemplateCreationFailed(format!(
                "block template exceeds max block size: {} > {}",
                self.metadata.total_size, config.max_block_size_bytes
            )));
        }
        if self.metadata.total_weight > config.max_block_weight {
            return Err(MinerError::TemplateCreationFailed(format!(
                "block template exceeds max block weight: {} > {}",
                self.metadata.total_weight, config.max_block_weight
            )));
        }
        if self.metadata.total_sigops > config.max_sigops {
            return Err(MinerError::TemplateCreationFailed(format!(
                "block template exceeds max sigops: {} > {}",
                self.metadata.total_sigops, config.max_sigops
            )));
        }
        Ok(())
    }
}

/// Builds a new block template from available transactions.
pub struct BlockTemplateBuilder {
    prev_hash: Option<Hash256>,
    difficulty_bits: Option<u32>,
    height: Option<u64>,
    timestamp: Option<Timestamp>,
    coinbase_script: Option<Vec<u8>>,
    candidates: Vec<TemplateTransaction>,
    config: MinerConfig,
}

impl BlockTemplateBuilder {
    /// Create a new template builder.
    pub fn new(config: MinerConfig) -> Self {
        Self {
            prev_hash: None,
            difficulty_bits: None,
            height: None,
            timestamp: None,
            coinbase_script: None,
            candidates: Vec::new(),
            config,
        }
    }

    /// Set the previous block hash.
    pub fn with_prev_hash(mut self, prev_hash: Hash256) -> Self {
        self.prev_hash = Some(prev_hash);
        self
    }

    /// Set the compact difficulty bits.
    pub fn with_difficulty_bits(mut self, bits: u32) -> Self {
        self.difficulty_bits = Some(bits);
        self
    }

    /// Set the block timestamp.
    pub fn with_timestamp(mut self, timestamp: Timestamp) -> Self {
        self.timestamp = Some(timestamp);
        self
    }

    /// Set the block height.
    pub fn with_height(mut self, height: u64) -> Self {
        self.height = Some(height);
        self
    }

    /// Set the coinbase commitment script.
    pub fn with_coinbase_script(mut self, coinbase_script: Vec<u8>) -> Self {
        self.coinbase_script = Some(coinbase_script);
        self
    }

    /// Add candidate transactions to the template.
    pub fn with_transactions(mut self, transactions: Vec<TemplateTransaction>) -> Self {
        self.candidates = transactions;
        self
    }

    fn generate_template_id() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or_default()
    }

    fn collect_package<'a>(
        transaction: &'a TemplateTransaction,
        candidate_map: &HashMap<TransactionId, &'a TemplateTransaction>,
        selected_ids: &HashSet<TransactionId>,
        visiting: &mut HashSet<TransactionId>,
        package: &mut Vec<&'a TemplateTransaction>,
    ) -> Result<(), MinerError> {
        if selected_ids.contains(&transaction.txid) {
            return Ok(());
        }
        if !visiting.insert(transaction.txid) {
            return Err(MinerError::TemplateCreationFailed(format!(
                "cyclic dependency detected for {}",
                transaction.txid
            )));
        }

        for parent_id in &transaction.parents {
            if selected_ids.contains(parent_id) {
                continue;
            }
            let parent = candidate_map.get(parent_id).ok_or_else(|| {
                MinerError::TemplateCreationFailed(format!(
                    "missing parent transaction {}",
                    parent_id
                ))
            })?;
            Self::collect_package(parent, candidate_map, selected_ids, visiting, package)?;
        }

        if !selected_ids.contains(&transaction.txid)
            && !package
                .iter()
                .any(|existing| existing.txid == transaction.txid)
        {
            package.push(transaction);
        }
        Ok(())
    }
    /// Build the block template.
    pub fn build(self) -> Result<BlockTemplate, MinerError> {
        let prev_hash = self.prev_hash.ok_or_else(|| {
            MinerError::TemplateCreationFailed("previous hash is required".into())
        })?;
        let difficulty_bits = self.difficulty_bits.ok_or_else(|| {
            MinerError::TemplateCreationFailed("difficulty bits are required".into())
        })?;
        let height = self.height.unwrap_or_default();
        let timestamp = self.timestamp.unwrap_or(Timestamp::now());
        let coinbase_script = self.coinbase_script.unwrap_or_default();

        let mut candidates = self.candidates;
        candidates.sort_by(|a, b| b.fee_rate.cmp(&a.fee_rate).then_with(|| b.fee.cmp(&a.fee)));

        let mut selected = Vec::new();
        let mut selected_ids = HashSet::new();
        let mut selected_size = 0usize;
        let mut selected_weight = 0usize;
        let mut selected_fees = 0u64;
        let mut selected_sigops = 0usize;
        let mut skipped_count = 0usize;
        let mut included_count = 0usize;
        let candidate_count = candidates.len();

        let candidate_map: HashMap<TransactionId, &TemplateTransaction> = candidates
            .iter()
            .map(|candidate| (candidate.txid, candidate))
            .collect();

        for candidate in &candidates {
            if selected_ids.contains(&candidate.txid) {
                continue;
            }

            let mut package = Vec::new();
            let mut visiting = HashSet::new();
            if Self::collect_package(
                candidate,
                &candidate_map,
                &selected_ids,
                &mut visiting,
                &mut package,
            )
            .is_err()
            {
                skipped_count += 1;
                continue;
            }

            let package_size: usize = package.iter().map(|tx| tx.size).sum();
            let package_weight: usize = package.iter().map(|tx| tx.weight).sum();
            let _package_fees: u64 = package.iter().map(|tx| tx.fee).sum();
            let package_sigops: usize = package.iter().map(|tx| tx.sigops).sum();

            if selected_size + package_size > self.config.max_block_size_bytes
                || selected_weight + package_weight > self.config.max_block_weight
                || selected_sigops + package_sigops > self.config.max_sigops
            {
                skipped_count += 1;
                continue;
            }

            for tx in package {
                if selected_ids.contains(&tx.txid) {
                    continue;
                }
                selected_size += tx.size;
                selected_weight += tx.weight;
                selected_fees = selected_fees.saturating_add(tx.fee);
                selected_sigops += tx.sigops;
                selected_ids.insert(tx.txid);
                selected.push(tx.clone());
                included_count += 1;
                if selected.len() >= self.config.max_template_transactions {
                    break;
                }
            }

            if selected.len() >= self.config.max_template_transactions {
                break;
            }
        }

        let metadata = TemplateMetadata {
            total_fees: selected_fees,
            selected_transactions: selected.len(),
            total_weight: selected_weight,
            total_size: selected_size,
            total_sigops: selected_sigops,
        };

        let statistics = TemplateStatistics {
            candidate_count,
            included_count,
            skipped_count,
        };

        let template = BlockTemplate {
            template_id: Self::generate_template_id(),
            prev_hash,
            difficulty_bits,
            height,
            timestamp,
            coinbase_script,
            transactions: selected,
            metadata,
            statistics,
        };

        template.validate(&self.config)?;
        Ok(template)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_block::{Transaction, TransactionInput, TransactionOutput};
    use zeta_common::hash::Hash256;
    use zeta_common::types::TransactionId;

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

    fn candidate_transaction(
        id: u8,
        fee: u64,
        fee_rate: u128,
        parents: &[TransactionId],
    ) -> TemplateTransaction {
        TemplateTransaction::new(
            Hash256::from([id; 32]),
            create_transaction(id),
            fee,
            fee_rate,
            250,
            1000,
            1,
            parents.iter().copied().collect(),
        )
    }

    #[test]
    fn block_template_includes_dependency_chain() {
        let parent_id = Hash256::from([1u8; 32]);
        let child_id = Hash256::from([2u8; 32]);

        let parent = candidate_transaction(1, 10, 100, &[]);
        let child = TemplateTransaction::new(
            child_id,
            create_transaction(2),
            5,
            200,
            250,
            1000,
            1,
            [parent_id].iter().copied().collect(),
        );
        let other = candidate_transaction(3, 20, 50, &[]);

        let config = MinerConfig {
            max_template_transactions: 2,
            ..Default::default()
        };
        let template = BlockTemplate::new(
            Hash256::from([0u8; 32]),
            0x2100ffff,
            1,
            Timestamp::now(),
            vec![parent.clone(), child.clone(), other.clone()],
            config,
        )
        .expect("template creation should succeed");

        assert!(template.transactions.iter().any(|tx| tx.txid == child.txid));
        assert!(template
            .transactions
            .iter()
            .any(|tx| tx.txid == parent.txid));
        assert!(!template.transactions.iter().any(|tx| tx.txid == other.txid));
        assert_eq!(template.statistics.candidate_count, 3);
        assert_eq!(template.statistics.included_count, 2);
    }
}
