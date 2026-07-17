//! RocksDB-based storage backend for ZetaCoin.
//!
//! This module implements persistent storage backends using RocksDB column
//! families. It implements the trait interfaces defined in `storage.rs` so it
//! can be injected anywhere the engine expects trait implementations.

use std::path::Path;
use std::sync::{Arc, Mutex};

use rocksdb::{
    ColumnFamilyDescriptor, IteratorMode, Options, WriteBatch as RocksWriteBatchInner, DB,
};

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::result::Result;
use zeta_common::traits::{Hashable, Serializable};
use zeta_common::ZetaError;

use crate::block::Block;
use crate::header::BlockHeader;
use crate::storage::{
    BlockIndexStorage, BlockStorage, HeaderStorage, MetadataStorage, UTXOStorage, UndoStorage,
    WriteBatch,
};

// Column family names
const CF_BLOCKS: &str = "blocks";
const CF_HEADERS: &str = "headers";
const CF_INDEX: &str = "block_index";
const CF_UTXO: &str = "utxo";
const CF_UNDO: &str = "undo";
const CF_METADATA: &str = "metadata";
const CF_CHAINSTATE: &str = "chainstate";

/// RocksDB wrapper holding a DB instance with the expected column families.
#[derive(Clone)]
pub struct RocksDbStorage {
    db: Arc<DB>,
}

impl RocksDbStorage {
    /// Open or create a RocksDB at the provided path with the required CFs.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        // Default options
        let mut opts = Options::default();
        opts.create_if_missing(true);
        opts.create_missing_column_families(true);

        let cfs = vec![
            ColumnFamilyDescriptor::new(CF_BLOCKS, Options::default()),
            ColumnFamilyDescriptor::new(CF_HEADERS, Options::default()),
            ColumnFamilyDescriptor::new(CF_INDEX, Options::default()),
            ColumnFamilyDescriptor::new(CF_UTXO, Options::default()),
            ColumnFamilyDescriptor::new(CF_UNDO, Options::default()),
            ColumnFamilyDescriptor::new(CF_METADATA, Options::default()),
            ColumnFamilyDescriptor::new(CF_CHAINSTATE, Options::default()),
        ];

        let db = DB::open_cf_descriptors(&opts, path, cfs)
            .map_err(|e| ZetaError::StorageError(format!("failed to open rocksdb: {}", e)))?;

        Ok(Self { db: Arc::new(db) })
    }

    fn cf_handle(&self, name: &str) -> Result<&rocksdb::ColumnFamily> {
        self.db
            .cf_handle(name)
            .ok_or_else(|| ZetaError::StorageError(format!("column family {} not found", name)))
    }
}

// -----------------------------
// Write batch implementation
// -----------------------------

/// RocksDB-backed WriteBatch implemented as an in-memory op-log.
/// On commit a RocksDB WriteBatch is constructed and written atomically.
pub struct RocksWriteBatch {
    ops: Arc<Mutex<Vec<Op>>>,
    db: Arc<DB>,
}

#[derive(Debug)]
enum Op {
    Put {
        cf: String,
        key: Vec<u8>,
        val: Vec<u8>,
    },
    Delete {
        cf: String,
        key: Vec<u8>,
    },
}

impl RocksWriteBatch {
    pub fn new(db: Arc<DB>) -> Self {
        Self {
            ops: Arc::new(Mutex::new(Vec::new())),
            db,
        }
    }

    pub fn put_cf(&self, cf: &str, key: &[u8], value: &[u8]) -> Result<()> {
        let mut ops = self
            .ops
            .lock()
            .map_err(|_| ZetaError::StorageError("batch mutex poisoned".into()))?;
        ops.push(Op::Put {
            cf: cf.to_string(),
            key: key.to_vec(),
            val: value.to_vec(),
        });
        Ok(())
    }

    pub fn delete_cf(&self, cf: &str, key: &[u8]) -> Result<()> {
        let mut ops = self
            .ops
            .lock()
            .map_err(|_| ZetaError::StorageError("batch mutex poisoned".into()))?;
        ops.push(Op::Delete {
            cf: cf.to_string(),
            key: key.to_vec(),
        });
        Ok(())
    }
}

impl WriteBatch for RocksWriteBatch {
    fn commit(&self) -> Result<()> {
        let ops = {
            let mut guard = self
                .ops
                .lock()
                .map_err(|_| ZetaError::StorageError("batch mutex poisoned".into()))?;
            std::mem::take(&mut *guard)
        };

        let mut wb = RocksWriteBatchInner::default();
        for op in ops.iter() {
            match op {
                Op::Put { cf, key, val } => {
                    let handle = self
                        .db
                        .cf_handle(cf.as_str())
                        .ok_or_else(|| ZetaError::StorageError(format!("cf {} not found", cf)))?;
                    wb.put_cf(handle, key, val);
                }
                Op::Delete { cf, key } => {
                    let handle = self
                        .db
                        .cf_handle(cf.as_str())
                        .ok_or_else(|| ZetaError::StorageError(format!("cf {} not found", cf)))?;
                    wb.delete_cf(handle, key);
                }
            }
        }
        self.db
            .write(wb)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb write failed: {}", e)))
    }

    fn rollback(&self) -> Result<()> {
        let mut guard = self
            .ops
            .lock()
            .map_err(|_| ZetaError::StorageError("batch mutex poisoned".into()))?;
        guard.clear();
        Ok(())
    }
}

// -----------------------------
// BlockStorage implementation
// -----------------------------

impl BlockStorage for RocksDbStorage {
    fn save_block(&self, block: Arc<Block>) -> Result<()> {
        let cf = self.cf_handle(CF_BLOCKS)?;
        let bh = block.block_hash();
        let key = bh.as_bytes();
        if self
            .db
            .get_cf(cf, key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
            .is_some()
        {
            return Err(ZetaError::ValidationError("duplicate block".into()));
        }
        let val = block
            .to_bytes()
            .map_err(|e| ZetaError::SerializationError(format!("block serialize failed: {}", e)))?;
        self.db
            .put_cf(cf, key, val)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn load_block(&self, hash: &Hash256) -> Result<Option<Arc<Block>>> {
        let cf = self.cf_handle(CF_BLOCKS)?;
        let key = hash.as_bytes();
        match self
            .db
            .get_cf(cf, key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
        {
            Some(bytes) => Ok(Some(Arc::new(Block::from_bytes(&bytes).map_err(|e| {
                ZetaError::SerializationError(format!("block deserialize failed: {}", e))
            })?))),
            None => Ok(None),
        }
    }

    fn delete_block(&self, hash: &Hash256) -> Result<()> {
        let cf = self.cf_handle(CF_BLOCKS)?;
        let key = hash.as_bytes();
        self.db
            .delete_cf(cf, key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb delete failed: {}", e)))?;
        Ok(())
    }

    fn has_block(&self, hash: &Hash256) -> Result<bool> {
        let cf = self.cf_handle(CF_BLOCKS)?;
        let key = hash.as_bytes();
        Ok(self
            .db
            .get_cf(cf, key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
            .is_some())
    }

    fn get_block_by_hash(&self, hash: &Hash256) -> Option<Arc<Block>> {
        self.load_block(hash).ok().flatten()
    }

    fn get_block_by_height(&self, height: BlockHeight) -> Vec<Arc<Block>> {
        // Scan headers CF for matching height and return blocks found in blocks CF.
        let mut out = Vec::new();
        if let Ok(cfh) = self.cf_handle(CF_HEADERS) {
            let iter = self.db.iterator_cf(cfh, IteratorMode::Start);
            for (_, v) in iter.flatten() {
                if let Ok(header) = BlockHeader::from_bytes(&v) {
                    if header.height == height {
                        if let Ok(Some(b)) = self.load_block(&header.hash()) {
                            out.push(b);
                        }
                    }
                }
            }
        }
        out
    }

    fn begin_batch(&self) -> Result<Box<dyn WriteBatch>> {
        Ok(Box::new(RocksWriteBatch::new(self.db.clone())))
    }
}

// -----------------------------
// HeaderStorage implementation
// -----------------------------

impl HeaderStorage for RocksDbStorage {
    fn save_header(&self, header: BlockHeader) -> Result<()> {
        let cf = self.cf_handle(CF_HEADERS)?;
        let hh = header.hash();
        let key = hh.as_bytes();
        if self
            .db
            .get_cf(cf, key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
            .is_some()
        {
            return Err(ZetaError::ValidationError("duplicate header".into()));
        }
        let val = header.to_bytes().map_err(|e| {
            ZetaError::SerializationError(format!("header serialize failed: {}", e))
        })?;
        self.db
            .put_cf(cf, key, val)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn load_header(&self, hash: &Hash256) -> Result<Option<BlockHeader>> {
        let cf = self.cf_handle(CF_HEADERS)?;
        match self
            .db
            .get_cf(cf, hash.as_bytes())
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
        {
            Some(bytes) => Ok(Some(BlockHeader::from_bytes(&bytes).map_err(|e| {
                ZetaError::SerializationError(format!("header deserialize failed: {}", e))
            })?)),
            None => Ok(None),
        }
    }

    fn get_tip(&self) -> Result<Option<BlockHeader>> {
        // Find max height in headers CF
        let cf = self.cf_handle(CF_HEADERS)?;
        let iter = self.db.iterator_cf(cf, IteratorMode::Start);
        let mut max_h: Option<BlockHeader> = None;
        for (_, v) in iter.flatten() {
            if let Ok(hdr) = BlockHeader::from_bytes(&v) {
                if max_h.as_ref().is_none_or(|m| hdr.height > m.height) {
                    max_h = Some(hdr);
                }
            }
        }
        Ok(max_h)
    }

    fn get_header_by_height(&self, height: BlockHeight) -> Vec<BlockHeader> {
        let mut out = Vec::new();
        if let Ok(cfh) = self.cf_handle(CF_HEADERS) {
            let iter = self.db.iterator_cf(cfh, IteratorMode::Start);
            for (_, v) in iter.flatten() {
                if let Ok(header) = BlockHeader::from_bytes(&v) {
                    if header.height == height {
                        out.push(header);
                    }
                }
            }
        }
        out
    }

    fn begin_batch(&self) -> Result<Box<dyn WriteBatch>> {
        Ok(Box::new(RocksWriteBatch::new(self.db.clone())))
    }
}

// -----------------------------
// BlockIndexStorage implementation
// -----------------------------

// Simple binary layout for index entry:
// height: u64 BE | prev_hash: 32 bytes | total_work: u128 BE | best_flag: u8 | child_count: u32 BE | children (child_count * 32 bytes)

fn pack_index_entry(
    height: u64,
    prev: &Hash256,
    total_work: u128,
    best: bool,
    children: &[Hash256],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(prev.as_bytes());
    out.extend_from_slice(&total_work.to_be_bytes());
    out.push(if best { 1 } else { 0 });
    out.extend_from_slice(&(children.len() as u32).to_be_bytes());
    for c in children {
        out.extend_from_slice(c.as_bytes());
    }
    out
}

fn unpack_index_entry(data: &[u8]) -> Option<(u64, Hash256, u128, bool, Vec<Hash256>)> {
    if data.len() < 8 + 32 + 16 + 1 + 4 {
        return None;
    }
    let mut offset = 0;
    let height = u64::from_be_bytes(data[offset..offset + 8].try_into().ok()?);
    offset += 8;
    let mut prev = [0u8; 32];
    prev.copy_from_slice(&data[offset..offset + 32]);
    let prev = Hash256::from(prev);
    offset += 32;
    let total_work = u128::from_be_bytes(data[offset..offset + 16].try_into().ok()?);
    offset += 16;
    let best = data[offset] != 0;
    offset += 1;
    let child_count = u32::from_be_bytes(data[offset..offset + 4].try_into().ok()?);
    offset += 4;
    let mut children = Vec::new();
    for _ in 0..child_count {
        let mut c = [0u8; 32];
        c.copy_from_slice(&data[offset..offset + 32]);
        children.push(Hash256::from(c));
        offset += 32;
    }
    Some((height, prev, total_work, best, children))
}

impl BlockIndexStorage for RocksDbStorage {
    fn save_index(&self, block: Arc<Block>, total_work: u128) -> Result<()> {
        let cf = self.cf_handle(CF_INDEX)?;
        let bh = block.block_hash();
        let key = bh.as_bytes();
        // Load existing children of parent to update
        let prev = block.header.previous_hash;
        let mut children = Vec::new();
        if let Some(parent_entry) = self
            .db
            .get_cf(cf, prev.as_bytes())
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
        {
            if let Some((_h, _p, _w, _b, ch)) = unpack_index_entry(&parent_entry) {
                children = ch;
            }
        }
        // Append this block to parent's children map
        if !children.iter().any(|c| c == &block.block_hash()) {
            children.push(block.block_hash());
            let parent_entry = pack_index_entry(
                block.header.height.as_u64() - 1,
                &block.header.previous_hash,
                0,
                false,
                &children,
            );
            self.db
                .put_cf(cf, prev.as_bytes(), parent_entry)
                .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        }
        let entry = pack_index_entry(
            block.header.height.as_u64(),
            &block.header.previous_hash,
            total_work,
            false,
            &Vec::new(),
        );
        self.db
            .put_cf(cf, key, entry)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn load_index(&self, hash: &Hash256) -> Result<Option<Arc<Block>>> {
        // Return block from blocks CF
        self.load_block(hash)
    }

    fn children(&self, hash: &Hash256) -> Vec<Arc<Block>> {
        let mut out = Vec::new();
        if let Ok(cf) = self.cf_handle(CF_INDEX) {
            if let Ok(Some(entry)) = self.db.get_cf(cf, hash.as_bytes()) {
                if let Some((_h, _p, _w, _b, children)) = unpack_index_entry(&entry) {
                    for c in children {
                        if let Ok(Some(b)) = self.load_block(&c) {
                            out.push(b);
                        }
                    }
                }
            }
        }
        out
    }

    fn parent(&self, block: &Block) -> Option<Arc<Block>> {
        self.load_block(&block.header.previous_hash).ok().flatten()
    }
}

// -----------------------------
// UTXO storage implementation
// -----------------------------

impl UTXOStorage for RocksDbStorage {
    fn save_coin(&self, coin: crate::storage::Coin) -> Result<()> {
        let cf = self.cf_handle(CF_UTXO)?;
        let mut key = coin.txid.as_bytes().to_vec();
        key.extend_from_slice(&coin.index.to_be_bytes());
        if self
            .db
            .get_cf(cf, &key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
            .is_some()
        {
            return Err(ZetaError::ValidationError("coin already exists".into()));
        }
        let val = coin.value.to_be_bytes().to_vec();
        self.db
            .put_cf(cf, key, val)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn spend_coin(&self, txid: &Hash256, index: u32) -> Result<()> {
        let cf = self.cf_handle(CF_UTXO)?;
        let mut key = txid.as_bytes().to_vec();
        key.extend_from_slice(&index.to_be_bytes());
        self.db
            .delete_cf(cf, key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb delete failed: {}", e)))?;
        Ok(())
    }

    fn restore_coin(&self, coin: crate::storage::Coin) -> Result<()> {
        self.save_coin(coin)
    }

    fn get_coin(&self, txid: &Hash256, index: u32) -> Result<Option<crate::storage::Coin>> {
        let cf = self.cf_handle(CF_UTXO)?;
        let mut key = txid.as_bytes().to_vec();
        key.extend_from_slice(&index.to_be_bytes());
        if let Some(v) = self
            .db
            .get_cf(cf, &key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
        {
            if v.len() == 8 {
                let arr: [u8; 8] = v[..8]
                    .try_into()
                    .map_err(|_| ZetaError::SerializationError("invalid coin value size".into()))?;
                let value = u64::from_be_bytes(arr);
                return Ok(Some(crate::storage::Coin {
                    txid: *txid,
                    index,
                    value,
                }));
            }
        }
        Ok(None)
    }

    fn contains(&self, txid: &Hash256, index: u32) -> Result<bool> {
        let cf = self.cf_handle(CF_UTXO)?;
        let mut key = txid.as_bytes().to_vec();
        key.extend_from_slice(&index.to_be_bytes());
        Ok(self
            .db
            .get_cf(cf, &key)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
            .is_some())
    }
}

// -----------------------------
// Undo storage implementation
// -----------------------------

impl UndoStorage for RocksDbStorage {
    fn save_undo(&self, block_hash: Hash256, undo: crate::storage::UndoRecord) -> Result<()> {
        let cf = self.cf_handle(CF_UNDO)?;
        let key = block_hash.as_bytes();
        let val = undo.data;
        self.db
            .put_cf(cf, key, val)
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn load_undo(&self, block_hash: &Hash256) -> Result<Option<crate::storage::UndoRecord>> {
        let cf = self.cf_handle(CF_UNDO)?;
        if let Some(v) = self
            .db
            .get_cf(cf, block_hash.as_bytes())
            .map_err(|e| ZetaError::StorageError(format!("rocksdb get failed: {}", e)))?
        {
            Ok(Some(crate::storage::UndoRecord { data: v }))
        } else {
            Ok(None)
        }
    }

    fn delete_undo(&self, block_hash: &Hash256) -> Result<()> {
        let cf = self.cf_handle(CF_UNDO)?;
        self.db
            .delete_cf(cf, block_hash.as_bytes())
            .map_err(|e| ZetaError::StorageError(format!("rocksdb delete failed: {}", e)))?;
        Ok(())
    }
}

// -----------------------------
// Metadata storage implementation
// -----------------------------

impl MetadataStorage for RocksDbStorage {
    fn save_best_hash(&self, hash: Hash256) -> Result<()> {
        let cf = self.cf_handle(CF_METADATA)?;
        self.db
            .put_cf(cf, b"best_hash", hash.as_bytes())
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn save_best_height(&self, height: BlockHeight) -> Result<()> {
        let cf = self.cf_handle(CF_METADATA)?;
        self.db
            .put_cf(cf, b"best_height", height.as_u64().to_be_bytes())
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn save_chain_work(&self, work: u128) -> Result<()> {
        let cf = self.cf_handle(CF_METADATA)?;
        self.db
            .put_cf(cf, b"total_work", work.to_be_bytes())
            .map_err(|e| ZetaError::StorageError(format!("rocksdb put failed: {}", e)))?;
        Ok(())
    }

    fn load_metadata(&self) -> Result<Option<crate::storage::ChainMetadata>> {
        let cf = self.cf_handle(CF_METADATA)?;
        let mut meta = None;
        if let Ok(Some(h)) = self.db.get_cf(cf, b"best_hash") {
            if h.len() == 32 {
                let mut hash = [0u8; 32];
                hash.copy_from_slice(&h);
                let best_hash = Hash256::from(hash);
                let best_height =
                    match self.db.get_cf(cf, b"best_height").map_err(|e| {
                        ZetaError::StorageError(format!("rocksdb get failed: {}", e))
                    })? {
                        Some(v) => {
                            let arr: [u8; 8] = v[..8].try_into().map_err(|_| {
                                ZetaError::SerializationError("invalid best_height size".into())
                            })?;
                            BlockHeight::new(u64::from_be_bytes(arr))
                        }
                        None => BlockHeight::new(0),
                    };
                let total_work =
                    match self.db.get_cf(cf, b"total_work").map_err(|e| {
                        ZetaError::StorageError(format!("rocksdb get failed: {}", e))
                    })? {
                        Some(v) => {
                            let arr: [u8; 16] = v[..16].try_into().map_err(|_| {
                                ZetaError::SerializationError("invalid total_work size".into())
                            })?;
                            u128::from_be_bytes(arr)
                        }
                        None => 0u128,
                    };
                meta = Some(crate::storage::ChainMetadata {
                    best_hash,
                    best_height,
                    total_work,
                });
            }
        }
        Ok(meta)
    }
}

// -----------------------------
// Exports
// -----------------------------

pub mod cf_names {
    pub const BLOCKS: &str = "blocks";
    pub const HEADERS: &str = "headers";
    pub const INDEX: &str = "block_index";
    pub const UTXO: &str = "utxo";
    pub const UNDO: &str = "undo";
    pub const METADATA: &str = "metadata";
    pub const CHAINSTATE: &str = "chainstate";
}

impl RocksDbStorage {
    /// Convenience: create and return a storage instance at `path`.
    pub fn create<P: AsRef<Path>>(path: P) -> Result<Self> {
        Self::open(path)
    }
}
