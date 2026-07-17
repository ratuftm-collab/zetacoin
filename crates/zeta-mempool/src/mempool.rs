use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use zeta_block::Transaction;
use zeta_common::types::TransactionId;

use zeta_chain::chain_view::ChainView;
use zeta_chain::coin_view::CoinView;
use zeta_chain::storage::{MetadataStorage, WriteBatch};
use zeta_chain::transaction_repository::TransactionRepository;

use crate::config::MempoolConfig;
use crate::error::{MempoolError, MempoolResult};
use crate::events::{MempoolEvent, MempoolEventPublisher};
use crate::metrics::MempoolMetrics;
use crate::types::{InputReference, OrphanEntry, TransactionEntry};
use crate::validation::{ValidationError, ValidationPipeline, ValidationPipelineBuilder};

#[derive(Clone, Debug, Eq, PartialEq)]
struct FeeRateKey {
    fee_rate: u128,
    received_at: u64,
    txid: TransactionId,
}

impl Ord for FeeRateKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.fee_rate
            .cmp(&other.fee_rate)
            .then_with(|| self.received_at.cmp(&other.received_at))
            .then_with(|| self.txid.as_bytes().cmp(other.txid.as_bytes()))
    }
}

impl PartialOrd for FeeRateKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl From<&TransactionEntry> for FeeRateKey {
    fn from(entry: &TransactionEntry) -> Self {
        Self {
            fee_rate: entry.fee_rate,
            received_at: entry.received_at,
            txid: entry.txid,
        }
    }
}

struct FeeRateIndex {
    by_rate: BTreeSet<FeeRateKey>,
    lookup: HashMap<TransactionId, FeeRateKey>,
}

impl FeeRateIndex {
    fn new() -> Self {
        Self {
            by_rate: BTreeSet::new(),
            lookup: HashMap::new(),
        }
    }

    fn insert(&mut self, entry: &TransactionEntry) {
        let key = FeeRateKey::from(entry);
        self.by_rate.insert(key.clone());
        self.lookup.insert(entry.txid, key);
    }

    fn remove(&mut self, txid: &TransactionId) {
        if let Some(key) = self.lookup.remove(txid) {
            self.by_rate.remove(&key);
        }
    }

    fn highest_to_lowest(&self) -> Vec<TransactionId> {
        self.by_rate.iter().rev().map(|key| key.txid).collect()
    }

    #[allow(dead_code)]
    fn lowest(&self) -> Option<TransactionId> {
        self.by_rate.iter().next().map(|key| key.txid)
    }
}

struct OrphanPool {
    by_txid: HashMap<TransactionId, OrphanEntry>,
    by_input: HashMap<InputReference, HashSet<TransactionId>>,
    arrival_order: VecDeque<TransactionId>,
}

impl OrphanPool {
    fn new() -> Self {
        Self {
            by_txid: HashMap::new(),
            by_input: HashMap::new(),
            arrival_order: VecDeque::new(),
        }
    }

    fn contains(&self, txid: &TransactionId) -> bool {
        self.by_txid.contains_key(txid)
    }

    fn insert(&mut self, orphan: OrphanEntry) {
        let txid = orphan.txid;
        for input in &orphan.missing_inputs {
            self.by_input.entry(*input).or_default().insert(txid);
        }
        self.arrival_order.push_back(txid);
        self.by_txid.insert(txid, orphan);
    }

    fn remove(&mut self, txid: &TransactionId) -> Option<OrphanEntry> {
        if let Some(orphan) = self.by_txid.remove(txid) {
            for input in &orphan.missing_inputs {
                if let Some(set) = self.by_input.get_mut(input) {
                    set.remove(txid);
                    if set.is_empty() {
                        self.by_input.remove(input);
                    }
                }
            }
            self.arrival_order.retain(|id| id != txid);
            Some(orphan)
        } else {
            None
        }
    }

    fn len(&self) -> usize {
        self.by_txid.len()
    }

    fn prune_expired(&mut self, now: u64) -> Vec<TransactionId> {
        let expired: Vec<TransactionId> = self
            .by_txid
            .iter()
            .filter_map(|(txid, orphan)| {
                if orphan.expires_at <= now {
                    Some(*txid)
                } else {
                    None
                }
            })
            .collect();

        for txid in &expired {
            self.remove(txid);
        }

        expired
    }

    fn prune_to_limit(&mut self, limit: usize) -> Vec<TransactionId> {
        let mut removed = Vec::new();
        while self.by_txid.len() > limit {
            if let Some(txid) = self.arrival_order.pop_front() {
                if self.remove(&txid).is_some() {
                    removed.push(txid);
                }
            } else {
                break;
            }
        }
        removed
    }

    #[allow(dead_code)]
    fn txids_for_input(&self, input: &InputReference) -> Vec<TransactionId> {
        self.by_input
            .get(input)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
    }

    fn all_ready_candidates<F>(&self, input_available: F) -> Vec<TransactionId>
    where
        F: Fn(&InputReference) -> bool,
    {
        self.by_txid
            .iter()
            .filter_map(|(txid, orphan)| {
                if orphan.missing_inputs.iter().all(&input_available) {
                    Some(*txid)
                } else {
                    None
                }
            })
            .collect()
    }

    fn clear(&mut self) {
        self.by_txid.clear();
        self.by_input.clear();
        self.arrival_order.clear();
    }
}

struct MempoolState {
    transactions: HashMap<TransactionId, TransactionEntry>,
    input_consumers: HashMap<InputReference, TransactionId>,
    parent_dependencies: HashMap<TransactionId, HashSet<TransactionId>>,
    child_dependencies: HashMap<TransactionId, HashSet<TransactionId>>,
    fee_rate_index: FeeRateIndex,
    orphan_pool: OrphanPool,
    memory_usage: usize,
}

impl MempoolState {
    fn new() -> Self {
        Self {
            transactions: HashMap::new(),
            input_consumers: HashMap::new(),
            parent_dependencies: HashMap::new(),
            child_dependencies: HashMap::new(),
            fee_rate_index: FeeRateIndex::new(),
            orphan_pool: OrphanPool::new(),
            memory_usage: 0,
        }
    }
}

/// In-memory transaction mempool.
#[allow(dead_code)]
#[derive(Clone)]
pub struct Mempool {
    chain_view: Arc<dyn ChainView>,
    coin_view: Arc<dyn CoinView>,
    transaction_repository: Arc<dyn TransactionRepository>,
    metadata_storage: Arc<dyn MetadataStorage>,
    write_batch: Arc<dyn WriteBatch>,
    event_publisher: Arc<dyn MempoolEventPublisher>,
    validation_pipeline: Arc<ValidationPipeline>,
    config: MempoolConfig,
    metrics: Arc<dyn MempoolMetrics>,
    state: Arc<RwLock<MempoolState>>,
}

#[allow(dead_code)]
const COINBASE_MATURITY: u64 = 100;

#[allow(clippy::too_many_arguments)]
impl Mempool {
    /// Create a new mempool from explicit dependencies.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        chain_view: Arc<dyn ChainView>,
        coin_view: Arc<dyn CoinView>,
        transaction_repository: Arc<dyn TransactionRepository>,
        metadata_storage: Arc<dyn MetadataStorage>,
        write_batch: Arc<dyn WriteBatch>,
        event_publisher: Arc<dyn MempoolEventPublisher>,
        validation_pipeline: Arc<ValidationPipeline>,
        config: MempoolConfig,
        metrics: Arc<dyn MempoolMetrics>,
    ) -> Self {
        Self {
            chain_view,
            coin_view,
            transaction_repository,
            metadata_storage,
            write_batch,
            event_publisher,
            validation_pipeline,
            config,
            metrics,
            state: Arc::new(RwLock::new(MempoolState::new())),
        }
    }

    /// Create a builder for a new mempool.
    pub fn builder() -> MempoolBuilder {
        MempoolBuilder::new()
    }

    /// Submit a transaction to the mempool.
    pub fn submit_transaction(&self, transaction: Transaction) -> MempoolResult<TransactionId> {
        let txid = self.compute_txid(&transaction);
        self.emit_event(MempoolEvent::TransactionReceived { txid });
        self.metrics.record_transaction_received(&txid);

        let now = Self::now_secs();
        let mut state = self.state.write().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;

        if state.transactions.contains_key(&txid) || state.orphan_pool.contains(&txid) {
            return Err(MempoolError::DuplicateTransaction(txid));
        }

        let validation = self.validation_pipeline.validate(&transaction);
        let validation = match validation {
            Ok(result) => result,
            Err(error) => match &error {
                ValidationError::MissingInput { missing_inputs, .. } => {
                    let orphan = OrphanEntry {
                        txid,
                        transaction: transaction.clone(),
                        missing_inputs: missing_inputs.clone().into_iter().collect(),
                        fee: 0,
                        size: self.compute_transaction_size(&transaction),
                        received_at: now,
                        expires_at: now + self.config.orphan_ttl.as_secs(),
                    };
                    state.orphan_pool.insert(orphan);
                    self.metrics.record_orphan(&txid);
                    self.emit_event(MempoolEvent::OrphanAdded { txid });
                    self.enforce_orphan_limit_locked(&mut state);
                    return Ok(txid);
                }
                _ => {
                    self.emit_event(MempoolEvent::TransactionRejected {
                        txid,
                        reason: error.to_string(),
                    });
                    return Err(MempoolError::from(error));
                }
            },
        };

        let entry = TransactionEntry {
            txid,
            transaction: transaction.clone(),
            fee: validation.fee,
            fee_rate: self.compute_fee_rate(validation.fee, validation.virtual_size),
            size: validation.virtual_size,
            weight: validation.weight,
            received_at: now,
            expires_at: None,
            parents: validation.parents,
            children: HashSet::new(),
        };

        self.add_transaction_locked(entry, &mut state)?;
        self.promote_orphans_locked(&mut state)?;
        Ok(txid)
    }

    /// Remove a transaction from the mempool.
    pub fn remove_transaction(&self, txid: &TransactionId) -> MempoolResult<Vec<TransactionId>> {
        let mut state = self.state.write().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;
        let removed = self.remove_transaction_locked(txid, "manual removal", &mut state)?;
        Ok(removed)
    }

    /// Return true if the mempool contains the transaction.
    pub fn contains(&self, txid: &TransactionId) -> bool {
        if let Ok(state) = self.state.read() {
            state.transactions.contains_key(txid)
        } else {
            false
        }
    }

    /// Get a transaction by id.
    pub fn get(&self, txid: &TransactionId) -> Option<Transaction> {
        let state = self.state.read().ok()?;
        state
            .transactions
            .get(txid)
            .map(|entry| entry.transaction.clone())
    }

    /// Get all accepted mempool transactions.
    pub fn get_all(&self) -> Vec<Transaction> {
        if let Ok(state) = self.state.read() {
            state
                .transactions
                .values()
                .map(|entry| entry.transaction.clone())
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Return the number of accepted mempool transactions.
    pub fn size(&self) -> usize {
        if let Ok(state) = self.state.read() {
            state.transactions.len()
        } else {
            0
        }
    }

    /// Estimate memory usage of the mempool including orphans.
    pub fn memory_usage(&self) -> usize {
        if let Ok(state) = self.state.read() {
            state.memory_usage
                + state
                    .orphan_pool
                    .by_txid
                    .values()
                    .map(|orphan| orphan.size)
                    .sum::<usize>()
        } else {
            0
        }
    }

    /// Clear the mempool and orphan pool.
    pub fn clear(&self) -> MempoolResult<()> {
        let mut state = self.state.write().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;

        for txid in state.transactions.keys().copied().collect::<Vec<_>>() {
            let _ = self.transaction_repository.remove_transaction(&txid);
        }

        state.transactions.clear();
        state.input_consumers.clear();
        state.parent_dependencies.clear();
        state.child_dependencies.clear();
        state.fee_rate_index = FeeRateIndex::new();
        state.orphan_pool.clear();
        state.memory_usage = 0;

        self.write_batch.commit().map_err(MempoolError::from)
    }

    /// Select a package for mining using fee rate and ancestor awareness.
    pub fn package_for_mining(&self) -> MempoolResult<Vec<Transaction>> {
        let state = self.state.read().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;

        let mut selected = Vec::new();
        let mut included = HashSet::new();
        let mut current_size = 0;
        let mut current_weight = 0;

        for txid in state.fee_rate_index.highest_to_lowest() {
            if included.contains(&txid) {
                continue;
            }

            let ancestors = self.find_ancestors_locked(&txid, &state);
            let candidate_ids: Vec<TransactionId> = ancestors
                .into_iter()
                .chain(std::iter::once(txid))
                .filter(|id| !included.contains(id))
                .collect();

            let candidate_entries: Vec<&TransactionEntry> = candidate_ids
                .iter()
                .filter_map(|id| state.transactions.get(id))
                .collect();

            let candidate_size: usize = candidate_entries.iter().map(|entry| entry.size).sum();
            let candidate_weight: usize = candidate_entries.iter().map(|entry| entry.weight).sum();

            if current_size + candidate_size > self.config.target_block_size_bytes
                || current_weight + candidate_weight > self.config.target_block_weight
            {
                continue;
            }

            for entry in candidate_entries {
                included.insert(entry.txid);
                selected.push(entry.transaction.clone());
            }

            current_size += candidate_size;
            current_weight += candidate_weight;
        }

        let txids = selected.iter().map(|tx| self.compute_txid(tx)).collect();
        self.emit_event(MempoolEvent::PackageCreated { txids });
        Ok(selected)
    }

    /// Find conflicting transactions for a given transaction.
    pub fn find_conflicts(&self, transaction: &Transaction) -> Vec<TransactionId> {
        let state = match self.state.read() {
            Ok(state) => state,
            Err(_) => return Vec::new(),
        };

        transaction
            .inputs
            .iter()
            .filter_map(|input| {
                let reference = InputReference {
                    txid: input.prev_tx_hash,
                    index: input.prev_output_index,
                };
                state.input_consumers.get(&reference).copied()
            })
            .filter(|txid| self.compute_txid(transaction) != *txid)
            .collect()
    }

    /// Find all ancestor transactions for a mempool transaction.
    pub fn find_ancestors(&self, txid: &TransactionId) -> Vec<TransactionId> {
        if let Ok(state) = self.state.read() {
            self.find_ancestors_locked(txid, &state)
        } else {
            Vec::new()
        }
    }

    /// Find all descendant transactions for a mempool transaction.
    pub fn find_descendants(&self, txid: &TransactionId) -> Vec<TransactionId> {
        if let Ok(state) = self.state.read() {
            self.find_descendants_locked(txid, &state)
        } else {
            Vec::new()
        }
    }

    /// Remove expired transactions and orphans from the mempool.
    pub fn remove_expired(&self) -> MempoolResult<Vec<TransactionId>> {
        let now = Self::now_secs();
        let mut state = self.state.write().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;

        let expired_orphans = state.orphan_pool.prune_expired(now);
        for txid in &expired_orphans {
            self.emit_event(MempoolEvent::TransactionExpired { txid: *txid });
            self.metrics.record_expired(txid);
        }

        let expired_txs: Vec<TransactionId> = state
            .transactions
            .values()
            .filter_map(|entry| {
                if let Some(expires_at) = entry.expires_at {
                    if expires_at <= now {
                        Some(entry.txid)
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect();

        let mut removed = Vec::new();
        for txid in expired_txs {
            let removed_txids = self.remove_transaction_locked(&txid, "expired", &mut state)?;
            removed.extend(removed_txids);
        }

        removed.extend(expired_orphans);
        Ok(removed)
    }

    /// Remove transactions that conflict with the provided mempool transaction.
    pub fn remove_conflicted(&self, txid: &TransactionId) -> MempoolResult<Vec<TransactionId>> {
        let mut state = self.state.write().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;

        let tx = match state.transactions.get(txid) {
            Some(entry) => entry.transaction.clone(),
            None => return Ok(Vec::new()),
        };

        let conflicting_ids = self.find_conflicts(&tx);
        let mut removed = Vec::new();
        for conflict_id in conflicting_ids {
            let removed_ids =
                self.remove_transaction_locked(&conflict_id, "conflict", &mut state)?;
            removed.extend(removed_ids);
        }

        Ok(removed)
    }

    /// Remove transactions that are confirmed in the current chain state.
    pub fn remove_confirmed(&self) -> MempoolResult<Vec<TransactionId>> {
        let mut state = self.state.write().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;

        let mut removed = Vec::new();
        let txids: Vec<TransactionId> = state.transactions.keys().copied().collect();
        for txid in txids {
            if let Some(entry) = state.transactions.get(&txid) {
                let confirmed_output =
                    entry
                        .transaction
                        .outputs
                        .iter()
                        .enumerate()
                        .any(|(index, _)| {
                            self.coin_view
                                .have_coin(&txid, index as u32)
                                .is_ok_and(|has| has)
                        });
                if confirmed_output {
                    let removed_ids =
                        self.remove_transaction_locked(&txid, "confirmed", &mut state)?;
                    for id in &removed_ids {
                        self.emit_event(MempoolEvent::TransactionConfirmed { txid: *id });
                    }
                    removed.extend(removed_ids);
                }
            }
        }

        Ok(removed)
    }

    /// Remove transactions that spend the same inputs as chain state or higher-fee siblings.
    pub fn remove_double_spend(&self) -> MempoolResult<Vec<TransactionId>> {
        let mut state = self.state.write().map_err(|e| {
            MempoolError::InternalError(format!("mempool state lock poisoned: {}", e))
        })?;

        let mut input_conflicts: HashMap<InputReference, Vec<(TransactionId, u128)>> =
            HashMap::new();
        for entry in state.transactions.values() {
            for input in &entry.transaction.inputs {
                let reference = InputReference {
                    txid: input.prev_tx_hash,
                    index: input.prev_output_index,
                };
                input_conflicts
                    .entry(reference)
                    .or_default()
                    .push((entry.txid, entry.fee_rate));
            }
        }

        let mut removed = Vec::new();
        for (_input, entries) in input_conflicts {
            if entries.len() <= 1 {
                continue;
            }
            let mut sorted = entries;
            sorted.sort_by(|a, b| a.1.cmp(&b.1));
            let cutoff = sorted.len() - 1;
            for (txid, _) in sorted.into_iter().take(cutoff) {
                if state.transactions.contains_key(&txid) {
                    let removed_ids =
                        self.remove_transaction_locked(&txid, "double spend", &mut state)?;
                    removed.extend(removed_ids);
                }
            }
        }

        Ok(removed)
    }

    /// Get the size of the orphan pool.
    pub fn orphan_count(&self) -> usize {
        if let Ok(state) = self.state.read() {
            state.orphan_pool.len()
        } else {
            0
        }
    }

    fn emit_event(&self, event: MempoolEvent) {
        let _ = self.event_publisher.publish(event);
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }

    fn compute_txid(&self, transaction: &Transaction) -> TransactionId {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&transaction.version.to_be_bytes());
        hasher.update(&transaction.lock_time.to_be_bytes());
        hasher.update(&transaction.nonce.to_be_bytes());
        hasher.update(&transaction.signature);
        hasher.update(&(transaction.inputs.len() as u32).to_be_bytes());
        for input in &transaction.inputs {
            hasher.update(input.prev_tx_hash.as_bytes());
            hasher.update(&input.prev_output_index.to_be_bytes());
            hasher.update(&(input.script.len() as u32).to_be_bytes());
            hasher.update(&input.script);
        }
        hasher.update(&(transaction.outputs.len() as u32).to_be_bytes());
        for output in &transaction.outputs {
            hasher.update(&output.value.to_be_bytes());
            hasher.update(output.recipient.as_bytes());
            hasher.update(&(output.script.len() as u32).to_be_bytes());
            hasher.update(&output.script);
        }
        let hash = hasher.finalize();
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(hash.as_bytes());
        TransactionId::from(bytes)
    }

    fn compute_transaction_size(&self, transaction: &Transaction) -> usize {
        let mut size = 0;
        size += 4;
        size += 4;
        size += 8;
        size += 4;
        size += transaction.signature.len();
        size += 4;
        for input in &transaction.inputs {
            size += 32;
            size += 4;
            size += 4;
            size += input.script.len();
        }
        size += 4;
        for output in &transaction.outputs {
            size += 8;
            size += 32;
            size += 4;
            size += output.script.len();
        }
        size
    }

    fn compute_fee_rate(&self, fee: u64, size: usize) -> u128 {
        if size == 0 {
            return 0;
        }
        (fee as u128).saturating_mul(1000) / (size as u128)
    }

    fn is_input_available(
        &self,
        reference: &InputReference,
        state: &MempoolState,
    ) -> MempoolResult<bool> {
        if state.transactions.contains_key(&reference.txid) {
            if let Some(parent) = state.transactions.get(&reference.txid) {
                return Ok((reference.index as usize) < parent.transaction.outputs.len());
            }
        }

        self.coin_view
            .have_coin(&reference.txid, reference.index)
            .map_err(MempoolError::from)
    }

    #[allow(dead_code)]
    fn load_input_value(
        &self,
        reference: &InputReference,
        state: &MempoolState,
    ) -> MempoolResult<Option<u64>> {
        if let Some(parent) = state.transactions.get(&reference.txid) {
            if let Some(output) = parent.transaction.outputs.get(reference.index as usize) {
                return Ok(Some(output.value));
            }
            return Ok(None);
        }

        let coin = self
            .coin_view
            .get_coin(&reference.txid, reference.index)
            .map_err(MempoolError::from)?;

        Ok(coin.map(|c| c.amount.as_u64()))
    }

    fn add_transaction_locked(
        &self,
        entry: TransactionEntry,
        state: &mut MempoolState,
    ) -> MempoolResult<()> {
        let txid = entry.txid;
        for input in &entry.transaction.inputs {
            let reference = InputReference {
                txid: input.prev_tx_hash,
                index: input.prev_output_index,
            };
            state.input_consumers.insert(reference, txid);
        }

        for parent_txid in &entry.parents {
            state
                .child_dependencies
                .entry(*parent_txid)
                .or_default()
                .insert(txid);
            state
                .parent_dependencies
                .entry(txid)
                .or_default()
                .insert(*parent_txid);
        }

        self.transaction_repository
            .save_transaction(txid, entry.transaction.clone())
            .map_err(MempoolError::from)
            .and_then(|_| self.write_batch.commit().map_err(MempoolError::from))?;

        state.fee_rate_index.insert(&entry);
        state.memory_usage += entry.size;
        state.transactions.insert(txid, entry.clone());

        self.metrics
            .record_transaction_accepted(&txid, entry.fee_rate);
        self.emit_event(MempoolEvent::TransactionAccepted { txid });
        Ok(())
    }

    fn promote_orphans_locked(&self, state: &mut MempoolState) -> MempoolResult<()> {
        loop {
            let ready = state.orphan_pool.all_ready_candidates(|input| {
                self.is_input_available(input, state).unwrap_or(false)
            });
            if ready.is_empty() {
                break;
            }

            let mut promoted = Vec::new();
            for txid in ready {
                if let Some(orphan) = state.orphan_pool.remove(&txid) {
                    promoted.push(orphan.transaction);
                }
            }

            if promoted.is_empty() {
                break;
            }

            for transaction in promoted {
                let validation = self.validation_pipeline.validate(&transaction)?;
                let entry = TransactionEntry {
                    txid: self.compute_txid(&transaction),
                    transaction: transaction.clone(),
                    fee: validation.fee,
                    fee_rate: self.compute_fee_rate(validation.fee, validation.virtual_size),
                    size: validation.virtual_size,
                    weight: validation.weight,
                    received_at: Self::now_secs(),
                    expires_at: None,
                    parents: validation.parents,
                    children: HashSet::new(),
                };
                self.add_transaction_locked(entry, state)?;
                self.emit_event(MempoolEvent::OrphanPromoted {
                    txid: self.compute_txid(&transaction),
                });
            }
        }

        Ok(())
    }

    fn enforce_orphan_limit_locked(&self, state: &mut MempoolState) {
        let removed = state
            .orphan_pool
            .prune_to_limit(self.config.max_orphan_transactions);
        for txid in removed {
            self.emit_event(MempoolEvent::TransactionRemoved {
                txid,
                reason: "orphan limit exceeded".into(),
            });
        }
    }

    fn remove_transaction_locked(
        &self,
        txid: &TransactionId,
        reason: &str,
        state: &mut MempoolState,
    ) -> MempoolResult<Vec<TransactionId>> {
        let mut stack = vec![*txid];
        let mut removed = Vec::new();

        while let Some(current) = stack.pop() {
            if !state.transactions.contains_key(&current) {
                continue;
            }

            if let Some(children) = state.child_dependencies.get(&current) {
                for child in children {
                    stack.push(*child);
                }
            }

            if let Some(entry) = state.transactions.remove(&current) {
                for input in &entry.transaction.inputs {
                    let reference = InputReference {
                        txid: input.prev_tx_hash,
                        index: input.prev_output_index,
                    };
                    state.input_consumers.remove(&reference);
                }

                if let Some(parents) = state.parent_dependencies.remove(&current) {
                    for parent in parents {
                        if let Some(children) = state.child_dependencies.get_mut(&parent) {
                            children.remove(&current);
                        }
                    }
                }

                if let Some(children) = state.child_dependencies.remove(&current) {
                    for child in children {
                        if let Some(parents) = state.parent_dependencies.get_mut(&child) {
                            parents.remove(&current);
                        }
                    }
                }

                state.fee_rate_index.remove(&current);
                state.memory_usage = state.memory_usage.saturating_sub(entry.size);
                let _ = self.transaction_repository.remove_transaction(&current);
                self.metrics.record_transaction_removed(&current);
                self.emit_event(MempoolEvent::TransactionRemoved {
                    txid: current,
                    reason: reason.to_string(),
                });
                removed.push(current);
            }
        }

        Ok(removed)
    }

    fn find_ancestors_locked(
        &self,
        txid: &TransactionId,
        state: &MempoolState,
    ) -> Vec<TransactionId> {
        let mut result = Vec::new();
        let initial_txid = *txid;
        let mut stack = vec![initial_txid];
        let mut visited = HashSet::new();

        while let Some(current) = stack.pop() {
            if !visited.insert(current) {
                continue;
            }
            if let Some(parents) = state.parent_dependencies.get(&current) {
                for parent in parents {
                    stack.push(*parent);
                }
            }
        }

        for candidate in visited {
            if candidate != initial_txid {
                result.push(candidate);
            }
        }

        result
    }

    fn find_descendants_locked(
        &self,
        txid: &TransactionId,
        state: &MempoolState,
    ) -> Vec<TransactionId> {
        let mut result = Vec::new();
        let mut stack = vec![*txid];
        let mut visited = HashSet::new();

        while let Some(current) = stack.pop() {
            if !visited.insert(current) {
                continue;
            }
            if let Some(children) = state.child_dependencies.get(&current) {
                for child in children {
                    stack.push(*child);
                }
            }
        }

        for value in visited {
            if value != *txid {
                result.push(value);
            }
        }

        result
    }

    #[allow(dead_code)]
    fn duplicate_input(transaction: &Transaction) -> Option<TransactionId> {
        let mut seen = HashSet::new();
        for input in &transaction.inputs {
            let reference = InputReference {
                txid: input.prev_tx_hash,
                index: input.prev_output_index,
            };
            if !seen.insert(reference) {
                return Some(transaction.clone().inputs[0].prev_tx_hash);
            }
        }
        None
    }
}

/// Builder for the mempool.
pub struct MempoolBuilder {
    chain_view: Option<Arc<dyn ChainView>>,
    coin_view: Option<Arc<dyn CoinView>>,
    transaction_repository: Option<Arc<dyn TransactionRepository>>,
    metadata_storage: Option<Arc<dyn MetadataStorage>>,
    write_batch: Option<Arc<dyn WriteBatch>>,
    event_publisher: Option<Arc<dyn MempoolEventPublisher>>,
    validation_pipeline: Option<Arc<ValidationPipeline>>,
    config: Option<MempoolConfig>,
    metrics: Option<Arc<dyn MempoolMetrics>>,
}

impl MempoolBuilder {
    /// Create a new mempool builder.
    pub fn new() -> Self {
        Self {
            chain_view: None,
            coin_view: None,
            transaction_repository: None,
            metadata_storage: None,
            write_batch: None,
            event_publisher: None,
            validation_pipeline: None,
            config: None,
            metrics: None,
        }
    }

    /// Set the chain view dependency.
    pub fn with_chain_view(mut self, view: Arc<dyn ChainView>) -> Self {
        self.chain_view = Some(view);
        self
    }

    /// Set the coin view dependency.
    pub fn with_coin_view(mut self, view: Arc<dyn CoinView>) -> Self {
        self.coin_view = Some(view);
        self
    }

    /// Set the transaction repository dependency.
    pub fn with_transaction_repository(
        mut self,
        repository: Arc<dyn TransactionRepository>,
    ) -> Self {
        self.transaction_repository = Some(repository);
        self
    }

    /// Set the metadata storage dependency.
    pub fn with_metadata_storage(mut self, storage: Arc<dyn MetadataStorage>) -> Self {
        self.metadata_storage = Some(storage);
        self
    }

    /// Set the write batch dependency.
    pub fn with_write_batch(mut self, batch: Arc<dyn WriteBatch>) -> Self {
        self.write_batch = Some(batch);
        self
    }

    /// Set the event publisher.
    pub fn with_event_publisher(mut self, publisher: Arc<dyn MempoolEventPublisher>) -> Self {
        self.event_publisher = Some(publisher);
        self
    }

    /// Set the validation pipeline.
    pub fn with_validation_pipeline(mut self, pipeline: Arc<ValidationPipeline>) -> Self {
        self.validation_pipeline = Some(pipeline);
        self
    }

    /// Set the mempool configuration.
    pub fn with_config(mut self, config: MempoolConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Set the metrics collector.
    pub fn with_metrics(mut self, metrics: Arc<dyn MempoolMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Build the mempool.
    pub fn build(self) -> MempoolResult<Mempool> {
        let chain_view = self.chain_view.ok_or_else(|| {
            MempoolError::InternalError("chain_view dependency is required".into())
        })?;
        let coin_view = self.coin_view.ok_or_else(|| {
            MempoolError::InternalError("coin_view dependency is required".into())
        })?;
        let transaction_repository = self.transaction_repository.ok_or_else(|| {
            MempoolError::InternalError("transaction_repository dependency is required".into())
        })?;
        let metadata_storage = self.metadata_storage.ok_or_else(|| {
            MempoolError::InternalError("metadata_storage dependency is required".into())
        })?;
        let write_batch = self.write_batch.ok_or_else(|| {
            MempoolError::InternalError("write_batch dependency is required".into())
        })?;
        let event_publisher = self.event_publisher.ok_or_else(|| {
            MempoolError::InternalError("event_publisher dependency is required".into())
        })?;
        let config = self.config.unwrap_or_default();
        let metrics = self
            .metrics
            .unwrap_or_else(|| Arc::new(crate::metrics::NoOpMempoolMetrics));

        let validation_pipeline = if let Some(pipeline) = self.validation_pipeline {
            pipeline
        } else {
            let current_height = chain_view
                .best_height()
                .map_err(|err| MempoolError::InternalError(err.to_string()))?;
            let validation = ValidationPipelineBuilder::new()
                .with_chain_view(chain_view.clone())
                .with_coin_view(coin_view.clone())
                .with_transaction_repository(transaction_repository.clone())
                .with_event_publisher(event_publisher.clone())
                .with_config(config.clone())
                .with_current_height(current_height)
                .with_current_time(Mempool::now_secs())
                .build()
                .map_err(|err| MempoolError::InternalError(err.to_string()))?;
            Arc::new(validation)
        };

        Ok(Mempool::new(
            chain_view,
            coin_view,
            transaction_repository,
            metadata_storage,
            write_batch,
            event_publisher,
            validation_pipeline,
            config,
            metrics,
        ))
    }
}

impl Default for MempoolBuilder {
    fn default() -> Self {
        Self::new()
    }
}
