//! Block connection engine for ZetaCoin.
//!
//! This module implements the block connector responsible for applying and
//! reverting block state transitions. It remains backend-agnostic by depending
//! only on trait abstractions and delegates persistence to injected storage
//! interfaces.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use zeta_block::{outpoint::OutPoint, transaction::Transaction, Coin};
use zeta_common::amount::Amount;
use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::result::Result;
use zeta_common::timestamp::Timestamp;
use zeta_common::types::TransactionId;
use zeta_common::ZetaError;

use crate::block::Block;
use crate::chainstate::{ChainState, ChainStateStorage};
use crate::coin_view::CoinView;
use crate::events::{BlockEvent, EventPublisher};
use crate::storage::{MetadataStorage, UndoRecord, UndoStorage, WriteBatch};
use crate::transaction_repository::TransactionRepository;

/// Public API for block connection.
///
/// The connector is responsible for taking a validated block and executing the
/// canonical state transition by consuming inputs, creating outputs, generating
/// undo records, and updating chain state.
pub struct BlockConnector {
    coin_view: Arc<dyn CoinView>,
    chain_state_storage: Arc<dyn ChainStateStorage>,
    undo_storage: Arc<dyn UndoStorage>,
    metadata_storage: Arc<dyn MetadataStorage>,
    event_publisher: Arc<dyn EventPublisher>,
    transaction_repository: Option<Arc<dyn TransactionRepository>>,
    write_batch: Arc<dyn WriteBatch>,
}

/// Builder used to construct a [`BlockConnector`].
///
/// This builder allows dependency injection of all storage and event
/// abstractions required by the block connection engine.
#[derive(Default)]
pub struct BlockConnectorBuilder {
    coin_view: Option<Arc<dyn CoinView>>,
    chain_state_storage: Option<Arc<dyn ChainStateStorage>>,
    undo_storage: Option<Arc<dyn UndoStorage>>,
    metadata_storage: Option<Arc<dyn MetadataStorage>>,
    event_publisher: Option<Arc<dyn EventPublisher>>,
    transaction_repository: Option<Arc<dyn TransactionRepository>>,
    write_batch: Option<Arc<dyn WriteBatch>>,
}

/// Context object passed into block connection operations.
///
/// This context exposes the block being connected and the injected backend
/// abstractions required to perform state transition.
pub struct ConnectContext {
    pub block: Arc<Block>,
    pub chain_state: ChainState,
    pub coin_view: Arc<dyn CoinView>,
    pub chain_state_storage: Arc<dyn ChainStateStorage>,
    pub undo_storage: Arc<dyn UndoStorage>,
    pub metadata_storage: Arc<dyn MetadataStorage>,
    pub event_publisher: Arc<dyn EventPublisher>,
    pub transaction_repository: Option<Arc<dyn TransactionRepository>>,
    pub write_batch: Arc<dyn WriteBatch>,
}

/// Errors produced by the block connection engine.
#[derive(Debug)]
pub enum ConnectError {
    /// The connector has not been fully built.
    MissingDependency(String),
    /// The requested operation is not implemented in this phase.
    NotImplemented(String),
    /// A required transaction is missing from the repository.
    MissingTransaction(TransactionId),
    /// A required input coin was not found.
    MissingInput { txid: TransactionId, index: u32 },
    /// A transaction attempts to spend the same input twice.
    DoubleSpend { txid: TransactionId, index: u32 },
    /// Validation failed for the incoming transaction or block state.
    ValidationError(String),
    /// Storage backend failed.
    StorageError(String),
    /// Undo persistence failed.
    UndoError(String),
    /// Generic internal error.
    Internal(String),
}

/// Successful result returned by `connect_block`.
#[derive(Debug)]
pub struct ConnectResult {
    pub block_hash: Hash256,
    pub height: u64,
}

/// Successful result returned by `disconnect_block`.
#[derive(Debug)]
pub struct DisconnectResult {
    pub block_hash: Hash256,
    pub height: u64,
}

struct BlockUndoRecord {
    previous_chain_state: ChainState,
    spent_coins: Vec<Coin>,
    created_outpoints: Vec<OutPoint>,
}

impl BlockUndoRecord {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = vec![];

        bytes.push(match self.previous_chain_state.chain_id {
            zeta_common::network::Network::Mainnet => 0u8,
            zeta_common::network::Network::Testnet => 1u8,
            zeta_common::network::Network::Devnet => 2u8,
        });
        bytes.extend_from_slice(&self.previous_chain_state.total_work.to_be_bytes());
        bytes.extend_from_slice(&self.previous_chain_state.difficulty.to_be_bytes());
        bytes.extend_from_slice(
            &self
                .previous_chain_state
                .last_block_time
                .as_secs()
                .to_be_bytes(),
        );
        bytes.extend_from_slice(self.previous_chain_state.best_hash.as_bytes());
        bytes.extend_from_slice(&self.previous_chain_state.best_height.as_u64().to_be_bytes());
        bytes.extend_from_slice(self.previous_chain_state.genesis_hash.as_bytes());

        bytes.extend_from_slice(&(self.spent_coins.len() as u32).to_be_bytes());
        for coin in &self.spent_coins {
            let coin_bytes = coin.to_bytes_internal()?;
            bytes.extend_from_slice(&(coin_bytes.len() as u32).to_be_bytes());
            bytes.extend_from_slice(&coin_bytes);
        }

        bytes.extend_from_slice(&(self.created_outpoints.len() as u32).to_be_bytes());
        for outpoint in &self.created_outpoints {
            bytes.extend_from_slice(&outpoint.to_bytes_internal()?);
        }

        Ok(bytes)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut offset = 0;
        if bytes.len() < 1 + 16 + 4 + 8 + 32 + 8 + 32 + 4 {
            return Err(ZetaError::SerializationError(
                "undo record too short".into(),
            ));
        }

        let chain_id = bytes[offset];
        offset += 1;
        let total_work =
            u128::from_be_bytes(bytes[offset..offset + 16].try_into().map_err(|_| {
                ZetaError::SerializationError("undo record invalid total_work".into())
            })?);
        offset += 16;
        let difficulty =
            u32::from_be_bytes(bytes[offset..offset + 4].try_into().map_err(|_| {
                ZetaError::SerializationError("undo record invalid difficulty".into())
            })?);
        offset += 4;
        let last_block_time = Timestamp::from_secs(u64::from_be_bytes(
            bytes[offset..offset + 8].try_into().map_err(|_| {
                ZetaError::SerializationError("undo record invalid timestamp".into())
            })?,
        ));
        offset += 8;
        let mut best_hash_bytes = [0u8; 32];
        best_hash_bytes.copy_from_slice(&bytes[offset..offset + 32]);
        let best_hash = Hash256::from(best_hash_bytes);
        offset += 32;
        let best_height = BlockHeight::new(u64::from_be_bytes(
            bytes[offset..offset + 8]
                .try_into()
                .map_err(|_| ZetaError::SerializationError("undo record invalid height".into()))?,
        ));
        offset += 8;
        let mut genesis_hash_bytes = [0u8; 32];
        genesis_hash_bytes.copy_from_slice(&bytes[offset..offset + 32]);
        let genesis_hash = Hash256::from(genesis_hash_bytes);
        offset += 32;

        let chain_id = match chain_id {
            0 => zeta_common::network::Network::Mainnet,
            1 => zeta_common::network::Network::Testnet,
            2 => zeta_common::network::Network::Devnet,
            other => {
                return Err(ZetaError::SerializationError(format!(
                    "undo record invalid chain id: {}",
                    other
                )))
            }
        };

        let previous_chain_state = ChainState::new(
            chain_id,
            best_height,
            best_hash,
            total_work,
            difficulty,
            last_block_time,
            genesis_hash,
        )?;

        let spent_count =
            u32::from_be_bytes(bytes[offset..offset + 4].try_into().map_err(|_| {
                ZetaError::SerializationError("undo record invalid spent_count".into())
            })?) as usize;
        offset += 4;

        let mut spent_coins = Vec::with_capacity(spent_count);
        for _ in 0..spent_count {
            let coin_len =
                u32::from_be_bytes(bytes[offset..offset + 4].try_into().map_err(|_| {
                    ZetaError::SerializationError("undo record invalid coin length".into())
                })?) as usize;
            offset += 4;
            let coin_end = offset + coin_len;
            if coin_end > bytes.len() {
                return Err(ZetaError::SerializationError(
                    "undo record coin data truncated".into(),
                ));
            }
            let coin = Coin::from_bytes_internal(&bytes[offset..coin_end])?;
            offset = coin_end;
            spent_coins.push(coin);
        }

        let created_count =
            u32::from_be_bytes(bytes[offset..offset + 4].try_into().map_err(|_| {
                ZetaError::SerializationError("undo record invalid created count".into())
            })?) as usize;
        offset += 4;

        let mut created_outpoints = Vec::with_capacity(created_count);
        for _ in 0..created_count {
            if offset + 36 > bytes.len() {
                return Err(ZetaError::SerializationError(
                    "undo record outpoint data truncated".into(),
                ));
            }
            let outpoint = OutPoint::from_bytes_internal(&bytes[offset..offset + 36])?;
            offset += 36;
            created_outpoints.push(outpoint);
        }

        Ok(Self {
            previous_chain_state,
            spent_coins,
            created_outpoints,
        })
    }
}

impl BlockConnector {
    /// Create a new connector from the provided dependencies.
    pub fn new(
        coin_view: Arc<dyn CoinView>,
        chain_state_storage: Arc<dyn ChainStateStorage>,
        undo_storage: Arc<dyn UndoStorage>,
        metadata_storage: Arc<dyn MetadataStorage>,
        event_publisher: Arc<dyn EventPublisher>,
        transaction_repository: Option<Arc<dyn TransactionRepository>>,
        write_batch: Arc<dyn WriteBatch>,
    ) -> Self {
        Self {
            coin_view,
            chain_state_storage,
            undo_storage,
            metadata_storage,
            event_publisher,
            transaction_repository,
            write_batch,
        }
    }

    /// Create a builder for the connector.
    pub fn builder() -> BlockConnectorBuilder {
        BlockConnectorBuilder::default()
    }

    /// Connect a block, applying the state transition.
    pub fn connect_block(
        &self,
        context: ConnectContext,
    ) -> std::result::Result<ConnectResult, ConnectError> {
        let block_hash = context.block.block_hash();
        if context.block.header.previous_hash != context.chain_state.best_hash {
            return Err(ConnectError::ValidationError(
                "block previous hash does not match tip".into(),
            ));
        }

        if context.block.header.height
            != BlockHeight::new(context.chain_state.best_height.as_u64() + 1)
        {
            return Err(ConnectError::ValidationError(
                "block height does not extend current chain".into(),
            ));
        }

        let transactions = self.load_transactions(&context)?;
        self.validate_transactions(&context, &transactions)?;

        let undo_record = self
            .apply_transactions(&context, &transactions)
            .inspect_err(|_| {
                let _ = self.rollback();
            })?;
        self.save_undo_record(&context, block_hash, &undo_record)
            .inspect_err(|_| {
                let _ = self.rollback();
            })?;
        let new_chain_state = self.update_chain_state(&context).inspect_err(|_| {
            let _ = self.rollback();
        })?;
        self.commit().inspect_err(|_| {
            let _ = self.rollback();
        })?;

        self.publish_event(BlockEvent::BlockConnected {
            block_hash,
            height: new_chain_state.best_height,
            total_work: new_chain_state.total_work,
            timestamp: new_chain_state.last_block_time,
        })?;
        self.publish_event(BlockEvent::ChainTipUpdated {
            new_tip: block_hash,
            new_height: new_chain_state.best_height,
        })?;

        Ok(ConnectResult {
            block_hash,
            height: new_chain_state.best_height.as_u64(),
        })
    }

    /// Convenience helper that builds the required ConnectContext from the
    /// connector's internal storage dependencies and attempts to connect the
    /// provided block. This reduces duplication for callers that already have
    /// access to the connector instance but not its internal fields.
    pub fn connect_block_with_internal_state(
        &self,
        block: Arc<Block>,
    ) -> std::result::Result<ConnectResult, ConnectError> {
        // Load current chain state from storage
        let chain_state = self
            .chain_state_storage
            .load()
            .map_err(ConnectError::from)?;

        let context = ConnectContext {
            block,
            chain_state,
            coin_view: self.coin_view.clone(),
            chain_state_storage: self.chain_state_storage.clone(),
            undo_storage: self.undo_storage.clone(),
            metadata_storage: self.metadata_storage.clone(),
            event_publisher: self.event_publisher.clone(),
            transaction_repository: self.transaction_repository.clone(),
            write_batch: self.write_batch.clone(),
        };

        self.connect_block(context)
    }

    /// Persist transactions into the connector's configured transaction
    /// repository (if present). This is used by external submitters (e.g.
    /// miners) to ensure the repository contains transactions referenced by
    /// blocks prior to attempting connection.
    pub fn persist_transactions(
        &self,
        transactions: Vec<(TransactionId, Transaction)>,
    ) -> std::result::Result<(), ConnectError> {
        let repo = self
            .transaction_repository
            .as_ref()
            .ok_or_else(|| ConnectError::MissingDependency("transaction_repository".into()))?;
        match repo.save_many(transactions) {
            Ok(()) => Ok(()),
            Err(e) => {
                let msg = e.to_string();
                if msg.contains("transaction already exists") {
                    // Persist is idempotent for existing transactions — ignore.
                    Ok(())
                } else {
                    Err(ConnectError::from(e))
                }
            }
        }
    }

    /// Disconnect a block, reversing the state transition.
    pub fn disconnect_block(
        &self,
        context: ConnectContext,
    ) -> std::result::Result<DisconnectResult, ConnectError> {
        let block_hash = context.block.block_hash();
        if block_hash != context.chain_state.best_hash {
            return Err(ConnectError::ValidationError(
                "block is not current chain tip".into(),
            ));
        }
        if context.block.header.height != context.chain_state.best_height {
            return Err(ConnectError::ValidationError(
                "block height does not match chain tip".into(),
            ));
        }

        let undo = self.load_undo_record(&context, block_hash)?;
        self.restore_undo_record(&context, &undo)?;
        self.undo_storage
            .delete_undo(&block_hash)
            .map_err(ConnectError::from)?;

        let restored_chain_state = undo.previous_chain_state.clone();
        self.chain_state_storage
            .save(&restored_chain_state)
            .map_err(ConnectError::from)?;
        self.metadata_storage
            .save_best_hash(restored_chain_state.best_hash)
            .map_err(ConnectError::from)?;
        self.metadata_storage
            .save_best_height(restored_chain_state.best_height)
            .map_err(ConnectError::from)?;
        self.metadata_storage
            .save_chain_work(restored_chain_state.total_work)
            .map_err(ConnectError::from)?;

        self.commit()?;

        self.publish_event(BlockEvent::BlockDisconnected {
            block_hash,
            height: restored_chain_state.best_height,
            total_work: restored_chain_state.total_work,
            timestamp: restored_chain_state.last_block_time,
        })?;
        self.publish_event(BlockEvent::ChainTipUpdated {
            new_tip: restored_chain_state.best_hash,
            new_height: restored_chain_state.best_height,
        })?;

        Ok(DisconnectResult {
            block_hash,
            height: restored_chain_state.best_height.as_u64(),
        })
    }

    #[allow(dead_code)]
    fn prepare_context(
        &self,
        block: Arc<Block>,
    ) -> std::result::Result<ConnectContext, ConnectError> {
        let chain_state = self
            .chain_state_storage
            .load()
            .map_err(ConnectError::from)?;
        Ok(ConnectContext {
            block,
            chain_state,
            coin_view: Arc::clone(&self.coin_view),
            chain_state_storage: Arc::clone(&self.chain_state_storage),
            undo_storage: Arc::clone(&self.undo_storage),
            metadata_storage: Arc::clone(&self.metadata_storage),
            event_publisher: Arc::clone(&self.event_publisher),
            transaction_repository: self.transaction_repository.clone(),
            write_batch: Arc::clone(&self.write_batch),
        })
    }

    fn commit(&self) -> std::result::Result<(), ConnectError> {
        self.coin_view.flush().map_err(ConnectError::from)?;
        self.write_batch.commit().map_err(ConnectError::from)
    }

    fn rollback(&self) -> std::result::Result<(), ConnectError> {
        self.write_batch.rollback().map_err(ConnectError::from)
    }

    fn publish_event(&self, event: BlockEvent) -> std::result::Result<(), ConnectError> {
        self.event_publisher
            .publish(event)
            .map_err(|err| ConnectError::Internal(err.to_string()))
    }

    fn load_transactions(
        &self,
        context: &ConnectContext,
    ) -> std::result::Result<Vec<Transaction>, ConnectError> {
        if context.block.txs.is_empty() {
            return Ok(Vec::new());
        }

        let repo = context
            .transaction_repository
            .as_ref()
            .or(self.transaction_repository.as_ref())
            .ok_or_else(|| ConnectError::MissingDependency("transaction_repository".into()))?;

        let loaded = repo
            .load_many(&context.block.txs)
            .map_err(ConnectError::from)?;
        let mut transactions = Vec::with_capacity(loaded.len());
        for (idx, maybe_tx) in loaded.into_iter().enumerate() {
            if let Some(tx) = maybe_tx {
                transactions.push(tx);
            } else {
                return Err(ConnectError::MissingTransaction(context.block.txs[idx]));
            }
        }

        Ok(transactions)
    }

    fn validate_transactions(
        &self,
        context: &ConnectContext,
        transactions: &[Transaction],
    ) -> std::result::Result<(), ConnectError> {
        let mut seen_txids = HashSet::new();
        let mut spent_inputs = HashSet::new();
        let mut created_values: HashMap<OutPoint, u64> = HashMap::new();

        // Helper to detect coinbase transactions. Some miners encode coinbase
        // using a single sentinel input (prev_hash == 0, index == u32::MAX). Treat
        // either that form or an empty input vector as coinbase.
        fn is_coinbase(tx: &Transaction) -> bool {
            if tx.inputs.is_empty() {
                return true;
            }
            if tx.inputs.len() == 1 {
                let inp = &tx.inputs[0];
                return inp.prev_tx_hash == Hash256::from([0u8; 32])
                    && inp.prev_output_index == u32::MAX;
            }
            false
        }

        for (idx, tx) in transactions.iter().enumerate() {
            let txid = context.block.txs[idx];
            if !seen_txids.insert(txid) {
                return Err(ConnectError::ValidationError(
                    "duplicate transaction in block".into(),
                ));
            }

            let mut input_sum: u128 = 0;
            if !is_coinbase(tx) {
                for input in &tx.inputs {
                    let outpoint = OutPoint::new(input.prev_tx_hash, input.prev_output_index);
                    if !spent_inputs.insert(outpoint) {
                        return Err(ConnectError::DoubleSpend {
                            txid: input.prev_tx_hash,
                            index: input.prev_output_index,
                        });
                    }

                    if let Some(value) = created_values.get(&outpoint) {
                        input_sum = input_sum.checked_add(*value as u128).ok_or_else(|| {
                            ConnectError::ValidationError("input value overflow".into())
                        })?;
                        continue;
                    }

                    let coin = context
                        .coin_view
                        .get_coin(&input.prev_tx_hash, input.prev_output_index)
                        .map_err(ConnectError::from)?
                        .ok_or(ConnectError::MissingInput {
                            txid: input.prev_tx_hash,
                            index: input.prev_output_index,
                        })?;
                    input_sum = input_sum
                        .checked_add(coin.amount().as_u64() as u128)
                        .ok_or_else(|| {
                            ConnectError::ValidationError("input value overflow".into())
                        })?;
                }
            }

            let output_sum: u128 = tx.outputs.iter().map(|output| output.value as u128).sum();

            if !is_coinbase(tx) && output_sum > input_sum {
                return Err(ConnectError::ValidationError(
                    "transaction outputs exceed inputs".into(),
                ));
            }

            for (index, output) in tx.outputs.iter().enumerate() {
                let outpoint = OutPoint::new(txid, index as u32);
                if created_values.contains_key(&outpoint) {
                    return Err(ConnectError::ValidationError(
                        "duplicate output index in transaction".into(),
                    ));
                }
                created_values.insert(outpoint, output.value);
            }
        }

        Ok(())
    }

    fn apply_transactions(
        &self,
        context: &ConnectContext,
        transactions: &[Transaction],
    ) -> std::result::Result<BlockUndoRecord, ConnectError> {
        let mut spent_coins = Vec::new();
        let mut created_pending: HashMap<OutPoint, Coin> = HashMap::new();

        for (idx, tx) in transactions.iter().enumerate() {
            let txid = context.block.txs[idx];

            // Support coinbase sentinel pattern where a coinbase is represented
            // as a single input with prev_tx_hash == 0 and prev_output_index == u32::MAX.
            let is_coinbase = tx.inputs.is_empty()
                || (tx.inputs.len() == 1
                    && tx.inputs[0].prev_tx_hash == Hash256::from([0u8; 32])
                    && tx.inputs[0].prev_output_index == u32::MAX);
            if !is_coinbase {
                for input in &tx.inputs {
                    let outpoint = OutPoint::new(input.prev_tx_hash, input.prev_output_index);
                    if created_pending.remove(&outpoint).is_some() {
                        // Input consumes an output created earlier in the same block.
                        // The output never existed in the prior chain state, so it
                        // should not be added to the undo coin list.
                        context
                            .coin_view
                            .spend_coin(&input.prev_tx_hash, input.prev_output_index)
                            .map_err(ConnectError::from)?;
                    } else {
                        let coin = context
                            .coin_view
                            .get_coin(&input.prev_tx_hash, input.prev_output_index)
                            .map_err(ConnectError::from)?
                            .ok_or(ConnectError::MissingInput {
                                txid: input.prev_tx_hash,
                                index: input.prev_output_index,
                            })?;
                        spent_coins.push(coin.clone());
                        context
                            .coin_view
                            .spend_coin(&input.prev_tx_hash, input.prev_output_index)
                            .map_err(ConnectError::from)?;
                    }
                }
            }

            for (output_index, output) in tx.outputs.iter().enumerate() {
                let outpoint = OutPoint::new(txid, output_index as u32);
                let amount = Amount::new(output.value).map_err(ConnectError::from)?;
                let coin = Coin::new(
                    outpoint,
                    amount,
                    context.block.header.height,
                    // Mark coinbase if transaction is coinbase (support sentinel input pattern)
                    tx.inputs.is_empty()
                        || (tx.inputs.len() == 1
                            && tx.inputs[0].prev_tx_hash == Hash256::from([0u8; 32])
                            && tx.inputs[0].prev_output_index == u32::MAX),
                    output.script.clone(),
                );
                coin.validate().map_err(ConnectError::from)?;
                context.coin_view.add_coin(coin.clone())?;
                created_pending.insert(outpoint, coin);

                self.publish_event(BlockEvent::TransactionConnected {
                    txid,
                    block_hash: context.block.block_hash(),
                    height: context.block.header.height,
                })?;
            }
        }

        let created_outpoints = created_pending.keys().copied().collect();

        Ok(BlockUndoRecord {
            previous_chain_state: context.chain_state.clone(),
            spent_coins,
            created_outpoints,
        })
    }

    fn save_undo_record(
        &self,
        _context: &ConnectContext,
        block_hash: Hash256,
        undo: &BlockUndoRecord,
    ) -> std::result::Result<(), ConnectError> {
        let undo_bytes = undo.to_bytes().map_err(ConnectError::from)?;
        self.undo_storage
            .save_undo(block_hash, UndoRecord { data: undo_bytes })
            .map_err(ConnectError::from)
    }

    fn load_undo_record(
        &self,
        _context: &ConnectContext,
        block_hash: Hash256,
    ) -> std::result::Result<BlockUndoRecord, ConnectError> {
        let undo = self
            .undo_storage
            .load_undo(&block_hash)
            .map_err(ConnectError::from)?
            .ok_or_else(|| ConnectError::UndoError("undo record not found".into()))?;
        BlockUndoRecord::from_bytes(&undo.data).map_err(ConnectError::from)
    }

    fn restore_undo_record(
        &self,
        context: &ConnectContext,
        undo: &BlockUndoRecord,
    ) -> std::result::Result<(), ConnectError> {
        for outpoint in &undo.created_outpoints {
            context
                .coin_view
                .spend_coin(outpoint.txid(), outpoint.index)
                .map_err(ConnectError::from)?;
            self.publish_event(BlockEvent::TransactionDisconnected {
                txid: *outpoint.txid(),
                block_hash: context.block.block_hash(),
                height: context.block.header.height,
            })?;
        }

        for coin in &undo.spent_coins {
            let _ = context
                .coin_view
                .remove_coin(coin.outpoint().txid(), coin.outpoint().index())?;
            context.coin_view.add_coin(coin.clone())?;
        }

        Ok(())
    }

    fn update_chain_state(
        &self,
        context: &ConnectContext,
    ) -> std::result::Result<ChainState, ConnectError> {
        let current = &context.chain_state;
        let new_total_work = current
            .total_work
            .saturating_add(self.compute_block_work(&context.block.header));

        let new_state = ChainState::new(
            current.chain_id,
            context.block.header.height,
            context.block.block_hash(),
            new_total_work,
            context.block.header.difficulty_target,
            context.block.header.timestamp,
            current.genesis_hash,
        )?;

        self.chain_state_storage
            .save(&new_state)
            .map_err(ConnectError::from)?;
        self.metadata_storage
            .save_best_hash(new_state.best_hash)
            .map_err(ConnectError::from)?;
        self.metadata_storage
            .save_best_height(new_state.best_height)
            .map_err(ConnectError::from)?;
        self.metadata_storage
            .save_chain_work(new_state.total_work)
            .map_err(ConnectError::from)?;

        Ok(new_state)
    }

    fn compute_block_work(&self, header: &crate::header::BlockHeader) -> u128 {
        header.difficulty_target as u128
    }
}

impl BlockConnectorBuilder {
    /// Set the coin view dependency.
    pub fn with_coin_view(mut self, coin_view: Arc<dyn CoinView>) -> Self {
        self.coin_view = Some(coin_view);
        self
    }

    /// Set the chain state storage dependency.
    pub fn with_chain_state_storage(
        mut self,
        chain_state_storage: Arc<dyn ChainStateStorage>,
    ) -> Self {
        self.chain_state_storage = Some(chain_state_storage);
        self
    }

    /// Set the undo storage dependency.
    pub fn with_undo_storage(mut self, undo_storage: Arc<dyn UndoStorage>) -> Self {
        self.undo_storage = Some(undo_storage);
        self
    }

    /// Set the metadata storage dependency.
    pub fn with_metadata_storage(mut self, metadata_storage: Arc<dyn MetadataStorage>) -> Self {
        self.metadata_storage = Some(metadata_storage);
        self
    }

    /// Set the event publisher dependency.
    pub fn with_event_publisher(mut self, event_publisher: Arc<dyn EventPublisher>) -> Self {
        self.event_publisher = Some(event_publisher);
        self
    }

    /// Set the write batch dependency.
    pub fn with_write_batch(mut self, write_batch: Arc<dyn WriteBatch>) -> Self {
        self.write_batch = Some(write_batch);
        self
    }

    /// Set the transaction repository dependency.
    pub fn with_transaction_repository(
        mut self,
        transaction_repository: Arc<dyn TransactionRepository>,
    ) -> Self {
        self.transaction_repository = Some(transaction_repository);
        self
    }

    /// Build the connector from the configured dependencies.
    pub fn build(self) -> std::result::Result<BlockConnector, ConnectError> {
        let coin_view = self
            .coin_view
            .ok_or_else(|| ConnectError::MissingDependency("coin_view".into()))?;
        let chain_state_storage = self
            .chain_state_storage
            .ok_or_else(|| ConnectError::MissingDependency("chain_state_storage".into()))?;
        let undo_storage = self
            .undo_storage
            .ok_or_else(|| ConnectError::MissingDependency("undo_storage".into()))?;
        let metadata_storage = self
            .metadata_storage
            .ok_or_else(|| ConnectError::MissingDependency("metadata_storage".into()))?;
        let event_publisher = self
            .event_publisher
            .ok_or_else(|| ConnectError::MissingDependency("event_publisher".into()))?;
        let write_batch = self
            .write_batch
            .ok_or_else(|| ConnectError::MissingDependency("write_batch".into()))?;

        Ok(BlockConnector::new(
            coin_view,
            chain_state_storage,
            undo_storage,
            metadata_storage,
            event_publisher,
            self.transaction_repository,
            write_batch,
        ))
    }
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::MissingDependency(ref msg) => write!(f, "missing dependency: {}", msg),
            ConnectError::NotImplemented(ref msg) => write!(f, "not implemented: {}", msg),
            ConnectError::MissingTransaction(txid) => write!(f, "missing transaction: {}", txid),
            ConnectError::MissingInput { txid, index } => {
                write!(f, "missing input: {}:{}", txid, index)
            }
            ConnectError::DoubleSpend { txid, index } => {
                write!(f, "double spend: {}:{}", txid, index)
            }
            ConnectError::ValidationError(ref msg) => write!(f, "validation error: {}", msg),
            ConnectError::StorageError(ref msg) => write!(f, "storage error: {}", msg),
            ConnectError::UndoError(ref msg) => write!(f, "undo error: {}", msg),
            ConnectError::Internal(ref msg) => write!(f, "internal error: {}", msg),
        }
    }
}

impl std::error::Error for ConnectError {}

impl From<ZetaError> for ConnectError {
    fn from(err: ZetaError) -> Self {
        match err {
            ZetaError::StorageError(msg) => ConnectError::StorageError(msg),
            ZetaError::ValidationError(msg)
            | ZetaError::SerializationError(msg)
            | ZetaError::InvalidAmount(msg)
            | ZetaError::InvalidHash(msg)
            | ZetaError::InvalidSignature(msg)
            | ZetaError::InvalidPublicKey(msg)
            | ZetaError::InvalidPrivateKey(msg)
            | ZetaError::InvalidAddress(msg)
            | ZetaError::InvalidEncoding(msg)
            | ZetaError::ParseError(msg) => ConnectError::ValidationError(msg),
            ZetaError::InternalError(msg) => ConnectError::Internal(msg),
            other => ConnectError::Internal(format!("unexpected error: {}", other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chainstate::MemoryChainStateStorage;
    use crate::coin_database::CoinDatabase;
    use crate::events::MemoryEventPublisher;
    use crate::storage::{
        MemoryMetadataStorage, MemoryUTXOStorage, MemoryUndoStorage, MemoryWriteBatch,
    };
    use crate::transaction_repository::{MemoryTransactionRepository, TransactionStorage};
    use crate::utxo_set::UTXOSet;
    use std::sync::{Arc, Mutex};
    use zeta_block::transaction::{Transaction, TransactionInput, TransactionOutput};
    use zeta_common::hash::Hash256;
    use zeta_common::height::BlockHeight;
    use zeta_common::network::Network;
    use zeta_common::timestamp::Timestamp;
    use zeta_merkle::merkle_root;

    struct DummyCoinView;
    impl CoinView for DummyCoinView {
        fn get_coin(&self, _: &Hash256, _: u32) -> Result<Option<Coin>> {
            Ok(None)
        }
        fn have_coin(&self, _: &Hash256, _: u32) -> Result<bool> {
            Ok(false)
        }
        fn add_coin(&self, _: Coin) -> Result<()> {
            Ok(())
        }
        fn spend_coin(&self, _: &Hash256, _: u32) -> Result<()> {
            Ok(())
        }
        fn remove_coin(&self, _: &Hash256, _: u32) -> Result<Option<Coin>> {
            Ok(None)
        }
        fn flush(&self) -> Result<()> {
            Ok(())
        }
        fn snapshot(&self) -> Result<Box<dyn crate::coin_view::CoinSnapshot>> {
            Err(ZetaError::InternalError("not implemented".into()))
        }
    }

    fn sample_chain_state() -> ChainState {
        ChainState::new(
            Network::Devnet,
            BlockHeight::new(0),
            Hash256::from([0x11; 32]),
            0,
            1,
            Timestamp::from_secs(0),
            Hash256::from([2u8; 32]),
        )
        .unwrap()
    }

    fn sample_block(txs: Vec<TransactionId>, height: u64, previous_hash: Hash256) -> Block {
        let merkle_root = merkle_root(&txs).unwrap();
        let header = crate::header::BlockHeader::new(
            1,
            previous_hash,
            merkle_root,
            Timestamp::from_secs(height),
            1,
            0,
            BlockHeight::new(height),
            Network::Devnet,
            vec![],
        )
        .unwrap();
        Block::new(header, txs, vec![]).unwrap()
    }

    fn create_coin(txid: TransactionId, index: u32, value: u64) -> Coin {
        let outpoint = OutPoint::new(txid, index);
        let amount = Amount::new(value).unwrap();
        Coin::new(outpoint, amount, BlockHeight::new(0), false, vec![0x51])
    }

    fn build_connector(
        utxo_set: Arc<UTXOSet>,
        transaction_repo: Arc<MemoryTransactionRepository>,
        write_batch: Arc<dyn WriteBatch>,
    ) -> BlockConnector {
        BlockConnector::builder()
            .with_coin_view(utxo_set)
            .with_chain_state_storage(Arc::new(
                MemoryChainStateStorage::new(sample_chain_state()).unwrap(),
            ))
            .with_undo_storage(Arc::new(MemoryUndoStorage::new()))
            .with_metadata_storage(Arc::new(MemoryMetadataStorage::new()))
            .with_event_publisher(Arc::new(MemoryEventPublisher::new()))
            .with_transaction_repository(transaction_repo)
            .with_write_batch(write_batch)
            .build()
            .unwrap()
    }

    fn create_transaction(
        input_txid: TransactionId,
        input_index: u32,
        output_txid: TransactionId,
        output_value: u64,
    ) -> Transaction {
        Transaction::new(
            1,
            vec![TransactionInput {
                prev_tx_hash: input_txid,
                prev_output_index: input_index,
                script: vec![0x01],
            }],
            vec![TransactionOutput {
                value: output_value,
                recipient: output_txid,
                script: vec![0x51],
            }],
            0,
        )
    }

    #[test]
    fn connect_block_applies_utxo_changes_and_publishes_events() {
        let utxo_set = Arc::new(UTXOSet::new(CoinDatabase::new(Box::new(
            MemoryUTXOStorage::new(),
        ))));
        let repo = Arc::new(MemoryTransactionRepository::new());
        let write_batch = Arc::new(RecordingWriteBatch::new());
        let write_batch_clone = Arc::clone(&write_batch) as Arc<dyn WriteBatch>;
        let connector =
            build_connector(Arc::clone(&utxo_set), Arc::clone(&repo), write_batch_clone);

        let input_txid = TransactionId::from([0x11; 32]);
        let output_txid = TransactionId::from([0x22; 32]);
        let coin = create_coin(input_txid, 0, 100);
        utxo_set.add_coin(coin).unwrap();

        let tx = create_transaction(input_txid, 0, output_txid, 75);
        repo.save_transaction(output_txid, tx.clone()).unwrap();

        let block = sample_block(vec![output_txid], 1, Hash256::from([0x11; 32]));
        let context = connector.prepare_context(Arc::new(block)).unwrap();
        let result = connector.connect_block(context).unwrap();

        assert_eq!(result.height, 1);
        assert!(utxo_set.have_coin(&output_txid, 0).unwrap());
        assert!(!utxo_set.have_coin(&input_txid, 0).unwrap());
        assert!(write_batch.committed());
    }

    #[test]
    fn disconnect_block_restores_prior_utxo_state() {
        let utxo_set = Arc::new(UTXOSet::new(CoinDatabase::new(Box::new(
            MemoryUTXOStorage::new(),
        ))));
        let repo = Arc::new(MemoryTransactionRepository::new());
        let write_batch = Arc::new(MemoryWriteBatch::new());
        let connector = build_connector(Arc::clone(&utxo_set), Arc::clone(&repo), write_batch);

        let input_txid = TransactionId::from([0x11; 32]);
        let output_txid = TransactionId::from([0x22; 32]);
        let coin = create_coin(input_txid, 0, 100);
        utxo_set.add_coin(coin.clone()).unwrap();

        let tx = create_transaction(input_txid, 0, output_txid, 75);
        repo.save_transaction(output_txid, tx.clone()).unwrap();

        let block = sample_block(vec![output_txid], 1, Hash256::from([0x11; 32]));
        let connect_context = connector.prepare_context(Arc::new(block.clone())).unwrap();
        connector.connect_block(connect_context).unwrap();

        let disconnect_context = connector.prepare_context(Arc::new(block)).unwrap();
        let result = connector.disconnect_block(disconnect_context).unwrap();

        assert_eq!(result.height, 0);
        assert!(utxo_set.have_coin(&input_txid, 0).unwrap());
        assert!(!utxo_set.have_coin(&output_txid, 0).unwrap());
    }

    #[test]
    fn connect_block_missing_transaction_returns_error() {
        let utxo_set = Arc::new(UTXOSet::new(CoinDatabase::new(Box::new(
            MemoryUTXOStorage::new(),
        ))));
        let repo = Arc::new(MemoryTransactionRepository::new());
        let write_batch = Arc::new(MemoryWriteBatch::new());
        let connector = build_connector(Arc::clone(&utxo_set), Arc::clone(&repo), write_batch);

        let block_txid = TransactionId::from([0x33; 32]);
        let block = sample_block(vec![block_txid], 1, Hash256::from([0x11; 32]));
        let context = connector.prepare_context(Arc::new(block)).unwrap();
        let err = connector.connect_block(context).unwrap_err();
        assert!(matches!(err, ConnectError::MissingTransaction(_)));
    }

    #[test]
    fn connect_block_missing_input_returns_error() {
        let utxo_set = Arc::new(UTXOSet::new(CoinDatabase::new(Box::new(
            MemoryUTXOStorage::new(),
        ))));
        let repo = Arc::new(MemoryTransactionRepository::new());
        let write_batch = Arc::new(MemoryWriteBatch::new());
        let connector = build_connector(Arc::clone(&utxo_set), Arc::clone(&repo), write_batch);

        let input_txid = TransactionId::from([0x11; 32]);
        let output_txid = TransactionId::from([0x22; 32]);
        let tx = create_transaction(input_txid, 0, output_txid, 75);
        repo.save_transaction(output_txid, tx.clone()).unwrap();

        let block = sample_block(vec![output_txid], 1, Hash256::from([0x11; 32]));
        let context = connector.prepare_context(Arc::new(block)).unwrap();
        let err = connector.connect_block(context).unwrap_err();
        assert!(matches!(err, ConnectError::MissingInput { .. }));
    }

    #[test]
    fn connect_block_double_spend_returns_error() {
        let utxo_set = Arc::new(UTXOSet::new(CoinDatabase::new(Box::new(
            MemoryUTXOStorage::new(),
        ))));
        let repo = Arc::new(MemoryTransactionRepository::new());
        let write_batch = Arc::new(MemoryWriteBatch::new());
        let connector = build_connector(Arc::clone(&utxo_set), Arc::clone(&repo), write_batch);

        let input_txid = TransactionId::from([0x11; 32]);
        utxo_set.add_coin(create_coin(input_txid, 0, 100)).unwrap();

        let txid = TransactionId::from([0x22; 32]);
        let tx = Transaction::new(
            1,
            vec![
                TransactionInput {
                    prev_tx_hash: input_txid,
                    prev_output_index: 0,
                    script: vec![0x01],
                },
                TransactionInput {
                    prev_tx_hash: input_txid,
                    prev_output_index: 0,
                    script: vec![0x01],
                },
            ],
            vec![TransactionOutput {
                value: 100,
                recipient: TransactionId::from([0x33; 32]),
                script: vec![0x51],
            }],
            0,
        );
        repo.save_transaction(txid, tx).unwrap();

        let block = sample_block(vec![txid], 1, Hash256::from([0x11; 32]));
        let context = connector.prepare_context(Arc::new(block)).unwrap();
        let err = connector.connect_block(context).unwrap_err();
        assert!(matches!(err, ConnectError::DoubleSpend { .. }));
    }

    #[test]
    fn connect_block_rollback_on_apply_failure() {
        let utxo_set = Arc::new(UTXOSet::new(CoinDatabase::new(Box::new(
            MemoryUTXOStorage::new(),
        ))));
        let repo = Arc::new(MemoryTransactionRepository::new());
        let write_batch = Arc::new(RecordingWriteBatch::new());
        let write_batch_clone = Arc::clone(&write_batch) as Arc<dyn WriteBatch>;
        let connector =
            build_connector(Arc::clone(&utxo_set), Arc::clone(&repo), write_batch_clone);

        let input_txid = TransactionId::from([0x11; 32]);
        utxo_set.add_coin(create_coin(input_txid, 0, 100)).unwrap();

        let txid = TransactionId::from([0x22; 32]);
        let tx = Transaction::new(
            1,
            vec![TransactionInput {
                prev_tx_hash: input_txid,
                prev_output_index: 0,
                script: vec![0x01],
            }],
            vec![TransactionOutput {
                value: 100,
                recipient: TransactionId::from([0x33; 32]),
                script: vec![],
            }],
            0,
        );
        repo.save_transaction(txid, tx).unwrap();

        let block = sample_block(vec![txid], 1, Hash256::from([0x11; 32]));
        let context = connector.prepare_context(Arc::new(block)).unwrap();
        let err = connector.connect_block(context).unwrap_err();

        assert!(matches!(err, ConnectError::ValidationError(_)));
        assert!(write_batch.rolled_back());
    }

    struct RecordingWriteBatch {
        committed: Arc<Mutex<bool>>,
        rolled_back: Arc<Mutex<bool>>,
    }

    impl RecordingWriteBatch {
        fn new() -> Self {
            Self {
                committed: Arc::new(Mutex::new(false)),
                rolled_back: Arc::new(Mutex::new(false)),
            }
        }

        fn committed(&self) -> bool {
            *self.committed.lock().unwrap()
        }

        fn rolled_back(&self) -> bool {
            *self.rolled_back.lock().unwrap()
        }
    }

    impl WriteBatch for RecordingWriteBatch {
        fn commit(&self) -> Result<()> {
            *self.committed.lock().unwrap() = true;
            Ok(())
        }
        fn rollback(&self) -> Result<()> {
            *self.rolled_back.lock().unwrap() = true;
            Ok(())
        }
    }

    #[test]
    fn builder_constructs_connector() {
        let connector = BlockConnector::builder()
            .with_coin_view(Arc::new(DummyCoinView))
            .with_chain_state_storage(Arc::new(
                MemoryChainStateStorage::new(
                    ChainState::new(
                        Network::Devnet,
                        BlockHeight::new(0),
                        Hash256::from([0x11; 32]),
                        0,
                        1,
                        Timestamp::from_secs(0),
                        Hash256::from([0x22; 32]),
                    )
                    .unwrap(),
                )
                .unwrap(),
            ))
            .with_undo_storage(Arc::new(MemoryUndoStorage::new()))
            .with_metadata_storage(Arc::new(MemoryMetadataStorage::new()))
            .with_event_publisher(Arc::new(MemoryEventPublisher::new()))
            .with_transaction_repository(Arc::new(MemoryTransactionRepository::new()))
            .with_write_batch(Arc::new(MemoryWriteBatch::new()))
            .build();

        assert!(connector.is_ok());
    }

    #[test]
    fn builder_rejects_missing_dependency() {
        let connector = BlockConnector::builder().build();
        assert!(matches!(connector, Err(ConnectError::MissingDependency(_))));
    }
}
