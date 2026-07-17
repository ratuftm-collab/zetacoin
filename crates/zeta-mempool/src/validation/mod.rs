//! Transaction validation pipeline for the ZetaCoin mempool.
//!
//! The validation pipeline separates transaction validation from mempool
//! admission logic. Each validator is responsible for a single check and the
//! pipeline executes validators in a deterministic order. This makes the
//! transaction admission logic extensible and easier to maintain.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use zeta_block::Transaction;
use zeta_common::height::BlockHeight;
use zeta_common::types::TransactionId;

use zeta_chain::chain_view::ChainView;
use zeta_chain::coin_view::CoinView;
use zeta_chain::transaction_repository::TransactionRepository;

use crate::config::MempoolConfig;
use crate::events::{MempoolEvent, MempoolEventPublisher};
use crate::types::InputReference;

/// Alias for the event publisher used by the validation pipeline.
pub type EventPublisher = dyn MempoolEventPublisher;

/// Result returned by validation pipeline operations.
pub type ValidationResultType<T> = std::result::Result<T, ValidationError>;

/// Validation stage for transaction admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValidationStage {
    Syntax,
    Size,
    Weight,
    Duplicate,
    CoinExistence,
    DoubleSpend,
    Signature,
    Script,
    Timelock,
    Sequence,
    CoinbaseMaturity,
    Fee,
    Dust,
    Dependency,
    Conflict,
    Standardness,
    Policy,
}

impl fmt::Display for ValidationStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                ValidationStage::Syntax => "Syntax",
                ValidationStage::Size => "Size",
                ValidationStage::Weight => "Weight",
                ValidationStage::Duplicate => "Duplicate",
                ValidationStage::CoinExistence => "CoinExistence",
                ValidationStage::DoubleSpend => "DoubleSpend",
                ValidationStage::Signature => "Signature",
                ValidationStage::Script => "Script",
                ValidationStage::Timelock => "Timelock",
                ValidationStage::Sequence => "Sequence",
                ValidationStage::CoinbaseMaturity => "CoinbaseMaturity",
                ValidationStage::Fee => "Fee",
                ValidationStage::Dust => "Dust",
                ValidationStage::Dependency => "Dependency",
                ValidationStage::Conflict => "Conflict",
                ValidationStage::Standardness => "Standardness",
                ValidationStage::Policy => "Policy",
            }
        )
    }
}

/// Errors produced by transaction validation.
#[derive(Debug)]
pub enum ValidationError {
    /// Transaction syntax failed.
    InvalidSyntax { txid: TransactionId, reason: String },
    /// Transaction is already present in the mempool repository.
    DuplicateTransaction(TransactionId),
    /// The transaction spends the same input more than once.
    DoubleSpend(TransactionId),
    /// One or more inputs are missing from the chain or mempool.
    MissingInput {
        txid: TransactionId,
        missing_inputs: Vec<InputReference>,
    },
    /// The signature is invalid or malformed.
    InvalidSignature(TransactionId),
    /// Script validation failed.
    ScriptFailure(TransactionId),
    /// The transaction lock time is not yet reached.
    TimelockViolation(TransactionId),
    /// The transaction violates sequence rules.
    SequenceViolation(TransactionId),
    /// A coinbase input has not reached maturity.
    ImmatureCoinbase(TransactionId),
    /// The transaction output value is dust.
    DustOutput(TransactionId),
    /// The transaction fee is below consensus requirements.
    InvalidFee(TransactionId),
    /// The transaction exceeds the maximum allowed size.
    OversizedTransaction(TransactionId),
    /// The transaction exceeds the maximum allowed weight.
    OverweightTransaction(TransactionId),
    /// The transaction is non-standard.
    NonStandardTransaction(TransactionId),
    /// The transaction conflicts with consensus state.
    ConflictDetected(TransactionId),
    /// The transaction is rejected by local policy.
    PolicyViolation(TransactionId, String),
    /// Internal error during validation.
    InternalError(String),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidationError::InvalidSyntax { txid, reason } => {
                write!(f, "invalid syntax for {}: {}", txid, reason)
            }
            ValidationError::DuplicateTransaction(txid) => {
                write!(f, "duplicate transaction: {}", txid)
            }
            ValidationError::DoubleSpend(txid) => write!(f, "double spend: {}", txid),
            ValidationError::MissingInput {
                txid,
                missing_inputs,
            } => write!(
                f,
                "missing inputs for {}: {}",
                txid,
                missing_inputs
                    .iter()
                    .map(|input| format!("{}: {}", input.txid, input.index))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            ValidationError::InvalidSignature(txid) => write!(f, "invalid signature: {}", txid),
            ValidationError::ScriptFailure(txid) => write!(f, "script failure: {}", txid),
            ValidationError::TimelockViolation(txid) => write!(f, "timelock violation: {}", txid),
            ValidationError::SequenceViolation(txid) => write!(f, "sequence violation: {}", txid),
            ValidationError::ImmatureCoinbase(txid) => {
                write!(f, "immature coinbase input: {}", txid)
            }
            ValidationError::DustOutput(txid) => write!(f, "dust output: {}", txid),
            ValidationError::InvalidFee(txid) => write!(f, "invalid fee: {}", txid),
            ValidationError::OversizedTransaction(txid) => {
                write!(f, "oversized transaction: {}", txid)
            }
            ValidationError::OverweightTransaction(txid) => {
                write!(f, "overweight transaction: {}", txid)
            }
            ValidationError::NonStandardTransaction(txid) => {
                write!(f, "non-standard transaction: {}", txid)
            }
            ValidationError::ConflictDetected(txid) => write!(f, "conflict detected: {}", txid),
            ValidationError::PolicyViolation(txid, reason) => {
                write!(f, "policy violation for {}: {}", txid, reason)
            }
            ValidationError::InternalError(reason) => write!(f, "internal error: {}", reason),
        }
    }
}

impl Error for ValidationError {}

/// Result returned by the validation pipeline when a transaction is accepted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidationResult {
    /// Whether the transaction passed validation.
    pub accepted: bool,
    /// The optional reject reason if validation failed.
    pub reject_reason: Option<String>,
    /// Calculated transaction fee.
    pub fee: u64,
    /// Estimated transaction weight.
    pub weight: usize,
    /// Estimated transaction virtual size.
    pub virtual_size: usize,
    /// Ancestor fee total for parent dependencies.
    pub ancestor_fee: u64,
    /// Ancestor size total for parent dependencies.
    pub ancestor_size: usize,
    /// Transaction conflicts discovered during validation.
    pub conflicts: Vec<TransactionId>,
    /// Non-fatal warnings emitted during validation.
    pub warnings: Vec<String>,
    /// Missing inputs, when the transaction is an orphan candidate.
    pub missing_inputs: Vec<InputReference>,
    /// Direct mempool parents for dependency tracking.
    pub parents: HashSet<TransactionId>,
}

impl ValidationResult {
    /// Create a fresh accepted validation result.
    pub fn new() -> Self {
        Self {
            accepted: true,
            reject_reason: None,
            fee: 0,
            weight: 0,
            virtual_size: 0,
            ancestor_fee: 0,
            ancestor_size: 0,
            conflicts: Vec::new(),
            warnings: Vec::new(),
            missing_inputs: Vec::new(),
            parents: HashSet::new(),
        }
    }
}

/// Shared dependencies for transaction validators.
#[derive(Clone)]
pub struct ValidationContext {
    /// Read-only blockchain view.
    pub chain_view: Arc<dyn ChainView>,
    /// UTXO provider.
    pub coin_view: Arc<dyn CoinView>,
    /// Transaction repository for mempool transactions.
    pub transaction_repository: Arc<dyn TransactionRepository>,
    /// Event publisher for validation lifecycle events.
    pub event_publisher: Arc<EventPublisher>,
    /// Consensus rules provider.
    pub consensus_policy: Arc<dyn ConsensusPolicy>,
    /// Node policy provider.
    pub network_policy: Arc<dyn NetworkPolicy>,
    /// Current chain height used for validation.
    pub current_height: BlockHeight,
    /// Current UNIX timestamp used for validation.
    pub current_time: u64,
}

/// Validator that performs a single transaction validation stage.
pub trait TransactionValidator: Send + Sync {
    /// The stage represented by this validator.
    fn stage(&self) -> ValidationStage;

    /// Validate a transaction and update the shared result object.
    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        result: &mut ValidationResult,
    ) -> ValidationResultType<()>;
}

/// Hook for validation metrics.
pub trait ValidationMetrics: Send + Sync {
    /// Record a validation attempt.
    fn record_validation_count(&self);

    /// Record a failed validation stage.
    fn record_failed_validation(&self, stage: ValidationStage);

    /// Record the average validation duration.
    fn record_average_validation_time(&self, duration: Duration);

    /// Record duration spent verifying signatures.
    fn record_signature_time(&self, duration: Duration);

    /// Record duration spent validating scripts.
    fn record_script_time(&self, duration: Duration);

    /// Record duration spent validating fee rules.
    fn record_fee_time(&self, duration: Duration);
}

/// No-op validation metrics implementation.
pub struct NoOpValidationMetrics;

impl ValidationMetrics for NoOpValidationMetrics {
    fn record_validation_count(&self) {}
    fn record_failed_validation(&self, _stage: ValidationStage) {}
    fn record_average_validation_time(&self, _duration: Duration) {}
    fn record_signature_time(&self, _duration: Duration) {}
    fn record_script_time(&self, _duration: Duration) {}
    fn record_fee_time(&self, _duration: Duration) {}
}

/// Consensus rules for transaction validation.
pub trait ConsensusPolicy: Send + Sync {
    /// Maximum allowed transaction size in bytes.
    fn max_transaction_size_bytes(&self) -> usize;

    /// Maximum allowed transaction weight.
    fn max_transaction_weight(&self) -> usize;

    /// Minimum required fee rate.
    fn min_fee_rate(&self) -> u128;

    /// Dust threshold for output values.
    fn dust_threshold(&self) -> u64;

    /// Coinbase maturity requirement.
    fn coinbase_maturity(&self) -> u64;
}

/// Node policy used for acceptance decisions.
pub trait NetworkPolicy: Send + Sync {
    /// Minimum fee rate required by this node.
    fn min_fee_rate(&self) -> u128;

    /// Maximum transaction weight allowed by policy.
    fn max_transaction_weight(&self) -> usize;

    /// Check whether the transaction version is standard.
    fn is_standard_version(&self, version: u32) -> bool;
}

struct DefaultConsensusPolicy {
    config: MempoolConfig,
}

impl DefaultConsensusPolicy {
    fn new(config: &MempoolConfig) -> Self {
        Self {
            config: config.clone(),
        }
    }
}

impl ConsensusPolicy for DefaultConsensusPolicy {
    fn max_transaction_size_bytes(&self) -> usize {
        self.config.max_transaction_size_bytes
    }

    fn max_transaction_weight(&self) -> usize {
        self.config.target_block_weight
    }

    fn min_fee_rate(&self) -> u128 {
        self.config.min_fee_rate
    }

    fn dust_threshold(&self) -> u64 {
        self.config.dust_threshold
    }

    fn coinbase_maturity(&self) -> u64 {
        100
    }
}

struct DefaultNetworkPolicy {
    config: MempoolConfig,
}

impl DefaultNetworkPolicy {
    fn new(config: &MempoolConfig) -> Self {
        Self {
            config: config.clone(),
        }
    }
}

impl NetworkPolicy for DefaultNetworkPolicy {
    fn min_fee_rate(&self) -> u128 {
        self.config.min_fee_rate
    }

    fn max_transaction_weight(&self) -> usize {
        self.config.target_block_weight
    }

    fn is_standard_version(&self, version: u32) -> bool {
        version == 1 || version == 2
    }
}

/// Validation pipeline that executes a sequence of validators.
pub struct ValidationPipeline {
    context: ValidationContext,
    validators: Vec<Box<dyn TransactionValidator>>,
    metrics: Arc<dyn ValidationMetrics>,
}

impl ValidationPipeline {
    /// Validate a transaction and return the result.
    pub fn validate(&self, transaction: &Transaction) -> ValidationResultType<ValidationResult> {
        let txid = compute_txid(transaction);
        let start = Instant::now();
        let _ = self
            .context
            .event_publisher
            .publish(MempoolEvent::ValidationStarted { txid });
        self.metrics.record_validation_count();

        let mut result = ValidationResult::new();
        result.virtual_size = transaction_size(transaction);
        result.weight = transaction_weight(transaction);

        for validator in &self.validators {
            let stage = validator.stage();
            let stage_start = Instant::now();
            let stage_result = validator.validate(&self.context, transaction, &mut result);
            let elapsed = stage_start.elapsed();
            match stage {
                ValidationStage::Signature => self.metrics.record_signature_time(elapsed),
                ValidationStage::Script => self.metrics.record_script_time(elapsed),
                ValidationStage::Fee => self.metrics.record_fee_time(elapsed),
                _ => {}
            }
            if let Err(error) = stage_result {
                self.metrics.record_failed_validation(stage);
                let _ = self.context.event_publisher.publish(match &error {
                    ValidationError::PolicyViolation(txid, reason) => {
                        MempoolEvent::PolicyRejected {
                            txid: *txid,
                            reason: reason.clone(),
                        }
                    }
                    ValidationError::InvalidSyntax { txid, reason } => {
                        MempoolEvent::ValidationFailed {
                            txid: *txid,
                            reason: reason.clone(),
                        }
                    }
                    ValidationError::InvalidSignature(txid)
                    | ValidationError::ScriptFailure(txid)
                    | ValidationError::TimelockViolation(txid)
                    | ValidationError::SequenceViolation(txid)
                    | ValidationError::ImmatureCoinbase(txid)
                    | ValidationError::DustOutput(txid)
                    | ValidationError::InvalidFee(txid)
                    | ValidationError::OversizedTransaction(txid)
                    | ValidationError::OverweightTransaction(txid)
                    | ValidationError::NonStandardTransaction(txid)
                    | ValidationError::ConflictDetected(txid)
                    | ValidationError::DuplicateTransaction(txid)
                    | ValidationError::DoubleSpend(txid)
                    | ValidationError::MissingInput { txid, .. } => {
                        MempoolEvent::ValidationFailed {
                            txid: *txid,
                            reason: error.to_string(),
                        }
                    }
                    ValidationError::InternalError(reason) => MempoolEvent::ValidationFailed {
                        txid: compute_txid(transaction),
                        reason: reason.clone(),
                    },
                });
                return Err(error);
            }
        }

        self.metrics.record_average_validation_time(start.elapsed());
        let _ = self
            .context
            .event_publisher
            .publish(MempoolEvent::ValidationPassed { txid });
        Ok(result)
    }

    /// Return configured validation stages in execution order.
    pub fn stages(&self) -> Vec<ValidationStage> {
        self.validators
            .iter()
            .map(|validator| validator.stage())
            .collect()
    }
}

/// Builder for the transaction validation pipeline.
pub struct ValidationPipelineBuilder {
    chain_view: Option<Arc<dyn ChainView>>,
    coin_view: Option<Arc<dyn CoinView>>,
    transaction_repository: Option<Arc<dyn TransactionRepository>>,
    event_publisher: Option<Arc<EventPublisher>>,
    consensus_policy: Option<Arc<dyn ConsensusPolicy>>,
    network_policy: Option<Arc<dyn NetworkPolicy>>,
    current_height: Option<BlockHeight>,
    current_time: Option<u64>,
    config: Option<MempoolConfig>,
    validators: Vec<Box<dyn TransactionValidator>>,
    metrics: Option<Arc<dyn ValidationMetrics>>,
}

impl ValidationPipelineBuilder {
    /// Create a new builder.
    pub fn new() -> Self {
        Self {
            chain_view: None,
            coin_view: None,
            transaction_repository: None,
            event_publisher: None,
            consensus_policy: None,
            network_policy: None,
            current_height: None,
            current_time: None,
            config: None,
            validators: Vec::new(),
            metrics: None,
        }
    }

    /// Set the chain view dependency.
    pub fn with_chain_view(mut self, chain_view: Arc<dyn ChainView>) -> Self {
        self.chain_view = Some(chain_view);
        self
    }

    /// Set the coin view dependency.
    pub fn with_coin_view(mut self, coin_view: Arc<dyn CoinView>) -> Self {
        self.coin_view = Some(coin_view);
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

    /// Set the event publisher dependency.
    pub fn with_event_publisher(mut self, event_publisher: Arc<EventPublisher>) -> Self {
        self.event_publisher = Some(event_publisher);
        self
    }

    /// Set the consensus policy.
    pub fn with_consensus_policy(mut self, consensus_policy: Arc<dyn ConsensusPolicy>) -> Self {
        self.consensus_policy = Some(consensus_policy);
        self
    }

    /// Set the network policy.
    pub fn with_network_policy(mut self, network_policy: Arc<dyn NetworkPolicy>) -> Self {
        self.network_policy = Some(network_policy);
        self
    }

    /// Set the current chain height used for validation.
    pub fn with_current_height(mut self, current_height: BlockHeight) -> Self {
        self.current_height = Some(current_height);
        self
    }

    /// Set the current UNIX time used for validation.
    pub fn with_current_time(mut self, current_time: u64) -> Self {
        self.current_time = Some(current_time);
        self
    }

    /// Set the mempool configuration used by default policy implementations.
    pub fn with_config(mut self, config: MempoolConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Add a custom validator to the pipeline.
    pub fn add_validator(mut self, validator: Box<dyn TransactionValidator>) -> Self {
        self.validators.push(validator);
        self
    }

    /// Set a custom validation metrics collector.
    pub fn with_metrics(mut self, metrics: Arc<dyn ValidationMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Build the pipeline.
    pub fn build(self) -> ValidationResultType<ValidationPipeline> {
        let chain_view = self.chain_view.ok_or_else(|| {
            ValidationError::InternalError("chain_view dependency is required".into())
        })?;
        let coin_view = self.coin_view.ok_or_else(|| {
            ValidationError::InternalError("coin_view dependency is required".into())
        })?;
        let transaction_repository = self.transaction_repository.ok_or_else(|| {
            ValidationError::InternalError("transaction_repository dependency is required".into())
        })?;
        let event_publisher = self.event_publisher.ok_or_else(|| {
            ValidationError::InternalError("event_publisher dependency is required".into())
        })?;
        let config = self.config.unwrap_or_default();
        let consensus_policy = self
            .consensus_policy
            .unwrap_or_else(|| Arc::new(DefaultConsensusPolicy::new(&config)));
        let network_policy = self
            .network_policy
            .unwrap_or_else(|| Arc::new(DefaultNetworkPolicy::new(&config)));
        let current_height = match self.current_height {
            Some(height) => height,
            None => chain_view
                .best_height()
                .map_err(|err| ValidationError::InternalError(err.to_string()))?,
        };
        let current_time = self.current_time.unwrap_or_else(current_time_secs);
        let metrics = self
            .metrics
            .unwrap_or_else(|| Arc::new(NoOpValidationMetrics));

        let context = ValidationContext {
            chain_view,
            coin_view,
            transaction_repository,
            event_publisher,
            consensus_policy,
            network_policy,
            current_height,
            current_time,
        };

        let mut validators: Vec<Box<dyn TransactionValidator>> = vec![
            Box::new(SyntaxValidator),
            Box::new(SizeValidator),
            Box::new(WeightValidator),
            Box::new(DuplicateValidator),
            Box::new(CoinExistenceValidator),
            Box::new(DoubleSpendValidator),
            Box::new(SignatureValidator),
            Box::new(ScriptValidator),
            Box::new(TimelockValidator),
            Box::new(SequenceValidator),
            Box::new(CoinbaseMaturityValidator),
            Box::new(FeeValidator),
            Box::new(DustValidator),
            Box::new(DependencyValidator),
            Box::new(ConflictValidator),
            Box::new(StandardnessValidator),
            Box::new(PolicyValidator),
        ];
        validators.extend(self.validators);

        Ok(ValidationPipeline {
            context,
            validators,
            metrics,
        })
    }
}

impl Default for ValidationPipelineBuilder {
    fn default() -> Self {
        Self::new()
    }
}

fn transaction_size(transaction: &Transaction) -> usize {
    let mut size = 4 + 4 + 8;
    size += 4 + transaction.signature.len();
    size += 4;
    for input in &transaction.inputs {
        size += 32;
        size += 4;
        size += 4 + input.script.len();
    }
    size += 4;
    for output in &transaction.outputs {
        size += 8;
        size += 32;
        size += 4 + output.script.len();
    }
    size
}

fn transaction_weight(transaction: &Transaction) -> usize {
    transaction_size(transaction) * 4
}

fn current_time_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|_| Duration::from_secs(0))
        .as_secs()
}

fn compute_txid(transaction: &Transaction) -> TransactionId {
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

fn input_reference(input: &zeta_block::TransactionInput) -> InputReference {
    InputReference {
        txid: input.prev_tx_hash,
        index: input.prev_output_index,
    }
}

fn collect_missing_inputs(
    transaction: &Transaction,
    context: &ValidationContext,
) -> ValidationResultType<Vec<InputReference>> {
    let mut missing = Vec::new();
    for input in &transaction.inputs {
        let reference = input_reference(input);
        if context
            .transaction_repository
            .contains_transaction(&reference.txid)
            .map_err(|err| ValidationError::InternalError(err.to_string()))?
        {
            let parent = context
                .transaction_repository
                .load_transaction(&reference.txid)
                .map_err(|err| ValidationError::InternalError(err.to_string()))?
                .ok_or_else(|| ValidationError::MissingInput {
                    txid: compute_txid(transaction),
                    missing_inputs: vec![reference],
                })?;
            if parent.outputs.get(reference.index as usize).is_none() {
                missing.push(reference);
            }
            continue;
        }

        let coin = context
            .coin_view
            .get_coin(&reference.txid, reference.index)
            .map_err(|err| ValidationError::InternalError(err.to_string()))?;
        if coin.is_none() {
            missing.push(reference);
        }
    }
    Ok(missing)
}

fn get_input_value(
    transaction: &Transaction,
    reference: &InputReference,
    context: &ValidationContext,
) -> ValidationResultType<u64> {
    let txid = compute_txid(transaction);
    if context
        .transaction_repository
        .contains_transaction(&reference.txid)
        .map_err(|err| ValidationError::InternalError(err.to_string()))?
    {
        let parent = context
            .transaction_repository
            .load_transaction(&reference.txid)
            .map_err(|err| ValidationError::InternalError(err.to_string()))?
            .ok_or_else(|| ValidationError::MissingInput {
                txid,
                missing_inputs: vec![*reference],
            })?;
        if let Some(output) = parent.outputs.get(reference.index as usize) {
            return Ok(output.value);
        }
        return Err(ValidationError::MissingInput {
            txid,
            missing_inputs: vec![*reference],
        });
    }

    let coin = context
        .coin_view
        .get_coin(&reference.txid, reference.index)
        .map_err(|err| ValidationError::InternalError(err.to_string()))?;
    if let Some(coin) = coin {
        Ok(coin.amount.as_u64())
    } else {
        Err(ValidationError::MissingInput {
            txid,
            missing_inputs: vec![*reference],
        })
    }
}

fn calculate_fee(
    transaction: &Transaction,
    context: &ValidationContext,
) -> ValidationResultType<u64> {
    let mut total_input: u128 = 0;
    for input in &transaction.inputs {
        let reference = input_reference(input);
        let amount = get_input_value(transaction, &reference, context)?;
        total_input = total_input.saturating_add(amount as u128);
    }
    let total_output: u128 = transaction
        .outputs
        .iter()
        .map(|output| output.value as u128)
        .sum();
    if total_input < total_output {
        return Err(ValidationError::InvalidFee(compute_txid(transaction)));
    }
    Ok((total_input - total_output) as u64)
}

fn calculate_ancestor_metrics(
    txid: &TransactionId,
    context: &ValidationContext,
    visited: &mut HashSet<TransactionId>,
    result: &mut ValidationResult,
) -> ValidationResultType<()> {
    if !visited.insert(*txid) {
        return Ok(());
    }

    let transaction = context
        .transaction_repository
        .load_transaction(txid)
        .map_err(|err| ValidationError::InternalError(err.to_string()))?
        .ok_or_else(|| {
            ValidationError::InternalError(format!("missing ancestor transaction: {}", txid))
        })?;

    let fee = calculate_fee(&transaction, context)?;
    result.ancestor_fee = result.ancestor_fee.saturating_add(fee);
    result.ancestor_size = result
        .ancestor_size
        .saturating_add(transaction_size(&transaction));

    for input in &transaction.inputs {
        let reference = input_reference(input);
        if context
            .transaction_repository
            .contains_transaction(&reference.txid)
            .map_err(|err| ValidationError::InternalError(err.to_string()))?
        {
            calculate_ancestor_metrics(&reference.txid, context, visited, result)?;
        }
    }
    Ok(())
}

struct SyntaxValidator;
impl TransactionValidator for SyntaxValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Syntax
    }

    fn validate(
        &self,
        _context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        if transaction.version == 0 {
            return Err(ValidationError::InvalidSyntax {
                txid: compute_txid(transaction),
                reason: "version must be non-zero".into(),
            });
        }
        if transaction.inputs.is_empty() {
            return Err(ValidationError::InvalidSyntax {
                txid: compute_txid(transaction),
                reason: "transaction requires at least one input".into(),
            });
        }
        if transaction.outputs.is_empty() {
            return Err(ValidationError::InvalidSyntax {
                txid: compute_txid(transaction),
                reason: "transaction requires at least one output".into(),
            });
        }
        Ok(())
    }
}

struct SizeValidator;
impl TransactionValidator for SizeValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Size
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let size = transaction_size(transaction);
        result.virtual_size = size;
        if size > context.consensus_policy.max_transaction_size_bytes() {
            return Err(ValidationError::OversizedTransaction(compute_txid(
                transaction,
            )));
        }
        Ok(())
    }
}

struct WeightValidator;
impl TransactionValidator for WeightValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Weight
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let weight = transaction_weight(transaction);
        result.weight = weight;
        if weight > context.consensus_policy.max_transaction_weight() {
            return Err(ValidationError::OverweightTransaction(compute_txid(
                transaction,
            )));
        }
        Ok(())
    }
}

struct DuplicateValidator;
impl TransactionValidator for DuplicateValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Duplicate
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let txid = compute_txid(transaction);
        if context
            .transaction_repository
            .contains_transaction(&txid)
            .map_err(|err| ValidationError::InternalError(err.to_string()))?
        {
            return Err(ValidationError::DuplicateTransaction(txid));
        }
        Ok(())
    }
}

struct CoinExistenceValidator;
impl TransactionValidator for CoinExistenceValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::CoinExistence
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let missing = collect_missing_inputs(transaction, context)?;
        if !missing.is_empty() {
            result.missing_inputs = missing.clone();
            return Err(ValidationError::MissingInput {
                txid: compute_txid(transaction),
                missing_inputs: missing,
            });
        }
        Ok(())
    }
}

struct DoubleSpendValidator;
impl TransactionValidator for DoubleSpendValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::DoubleSpend
    }

    fn validate(
        &self,
        _context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let mut seen = HashSet::new();
        for input in &transaction.inputs {
            let reference = input_reference(input);
            if !seen.insert(reference) {
                return Err(ValidationError::DoubleSpend(compute_txid(transaction)));
            }
        }
        Ok(())
    }
}

struct SignatureValidator;
impl TransactionValidator for SignatureValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Signature
    }

    fn validate(
        &self,
        _context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        if transaction.signature.len() != 64 {
            return Err(ValidationError::InvalidSignature(compute_txid(transaction)));
        }
        Ok(())
    }
}

struct ScriptValidator;
impl TransactionValidator for ScriptValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Script
    }

    fn validate(
        &self,
        _context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        for input in &transaction.inputs {
            if input.script.is_empty() || input.script.len() > 10_000 {
                return Err(ValidationError::ScriptFailure(compute_txid(transaction)));
            }
        }
        for output in &transaction.outputs {
            if output.script.is_empty() || output.script.len() > 10_000 {
                return Err(ValidationError::ScriptFailure(compute_txid(transaction)));
            }
        }
        Ok(())
    }
}

struct TimelockValidator;
impl TransactionValidator for TimelockValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Timelock
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        if transaction.lock_time as u64 > context.current_time {
            return Err(ValidationError::TimelockViolation(compute_txid(
                transaction,
            )));
        }
        Ok(())
    }
}

struct SequenceValidator;
impl TransactionValidator for SequenceValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Sequence
    }

    fn validate(
        &self,
        _context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        if transaction.inputs.is_empty() {
            return Err(ValidationError::SequenceViolation(compute_txid(
                transaction,
            )));
        }
        Ok(())
    }
}

struct CoinbaseMaturityValidator;
impl TransactionValidator for CoinbaseMaturityValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::CoinbaseMaturity
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        for input in &transaction.inputs {
            let reference = input_reference(input);
            if context
                .transaction_repository
                .contains_transaction(&reference.txid)
                .map_err(|err| ValidationError::InternalError(err.to_string()))?
            {
                continue;
            }
            if let Some(coin) = context
                .coin_view
                .get_coin(&reference.txid, reference.index)
                .map_err(|err| ValidationError::InternalError(err.to_string()))?
            {
                if coin.is_coinbase() {
                    let maturity = context.consensus_policy.coinbase_maturity();
                    if context
                        .current_height
                        .as_u64()
                        .saturating_sub(coin.height().as_u64())
                        < maturity
                    {
                        return Err(ValidationError::ImmatureCoinbase(compute_txid(transaction)));
                    }
                }
            }
        }
        Ok(())
    }
}

struct FeeValidator;
impl TransactionValidator for FeeValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Fee
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let fee = calculate_fee(transaction, context)?;
        result.fee = fee;
        let fee_rate = if result.virtual_size == 0 {
            0
        } else {
            (fee as u128).saturating_mul(1000) / result.virtual_size as u128
        };
        if fee_rate < context.consensus_policy.min_fee_rate() {
            return Err(ValidationError::InvalidFee(compute_txid(transaction)));
        }
        Ok(())
    }
}

struct DustValidator;
impl TransactionValidator for DustValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Dust
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        for output in &transaction.outputs {
            if output.value < context.consensus_policy.dust_threshold() {
                return Err(ValidationError::DustOutput(compute_txid(transaction)));
            }
        }
        Ok(())
    }
}

struct DependencyValidator;
impl TransactionValidator for DependencyValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Dependency
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let mut parents = HashSet::new();
        for input in &transaction.inputs {
            let parent_id = input.prev_tx_hash;
            if context
                .transaction_repository
                .contains_transaction(&parent_id)
                .map_err(|err| ValidationError::InternalError(err.to_string()))?
            {
                parents.insert(parent_id);
            }
        }
        result.parents = parents.clone();

        let mut visited = HashSet::new();
        for parent_id in parents {
            calculate_ancestor_metrics(&parent_id, context, &mut visited, result)?;
        }
        Ok(())
    }
}

struct ConflictValidator;
impl TransactionValidator for ConflictValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Conflict
    }

    fn validate(
        &self,
        _context: &ValidationContext,
        _transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        Ok(())
    }
}

struct StandardnessValidator;
impl TransactionValidator for StandardnessValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Standardness
    }

    fn validate(
        &self,
        _context: &ValidationContext,
        transaction: &Transaction,
        _result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        if transaction.version > 2 {
            return Err(ValidationError::NonStandardTransaction(compute_txid(
                transaction,
            )));
        }
        Ok(())
    }
}

struct PolicyValidator;
impl TransactionValidator for PolicyValidator {
    fn stage(&self) -> ValidationStage {
        ValidationStage::Policy
    }

    fn validate(
        &self,
        context: &ValidationContext,
        transaction: &Transaction,
        result: &mut ValidationResult,
    ) -> ValidationResultType<()> {
        let fee_rate = if result.virtual_size == 0 {
            0
        } else {
            (result.fee as u128).saturating_mul(1000) / result.virtual_size as u128
        };
        if fee_rate < context.network_policy.min_fee_rate() {
            return Err(ValidationError::PolicyViolation(
                compute_txid(transaction),
                format!("fee rate {} below node policy minimum", fee_rate),
            ));
        }
        if result.weight > context.network_policy.max_transaction_weight() {
            return Err(ValidationError::PolicyViolation(
                compute_txid(transaction),
                "transaction weight exceeds node policy limit".into(),
            ));
        }
        if !context
            .network_policy
            .is_standard_version(transaction.version)
        {
            return Err(ValidationError::PolicyViolation(
                compute_txid(transaction),
                "transaction version is non-standard".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MempoolConfig;
    use crate::events::MemoryMempoolEventPublisher;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use zeta_block::{Coin, OutPoint, Transaction, TransactionInput, TransactionOutput};
    use zeta_chain::block::Block;
    use zeta_chain::chain_view::ChainViewError;
    use zeta_chain::header::BlockHeader;
    use zeta_chain::index::BlockStatus;
    use zeta_chain::transaction_repository::MemoryTransactionRepository;
    use zeta_common::amount::Amount;
    use zeta_common::hash::Hash256;
    use zeta_common::height::BlockHeight;
    use zeta_common::result::Result as ZetaResult;
    use zeta_common::ZetaError;

    struct StubChainView;
    impl ChainView for StubChainView {
        fn best_tip(&self) -> std::result::Result<Hash256, ChainViewError> {
            Ok(Hash256::from_bytes([0u8; 32]))
        }
        fn best_height(&self) -> std::result::Result<BlockHeight, ChainViewError> {
            Ok(BlockHeight::new(100))
        }
        fn best_work(&self) -> std::result::Result<u128, ChainViewError> {
            Ok(0)
        }
        fn genesis(&self) -> std::result::Result<Arc<Block>, ChainViewError> {
            Err(ChainViewError::InvalidBestTip(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn active_chain(&self) -> std::result::Result<Vec<Arc<Block>>, ChainViewError> {
            Ok(Vec::new())
        }
        fn active_chain_hashes(&self) -> std::result::Result<Vec<Hash256>, ChainViewError> {
            Ok(Vec::new())
        }
        fn active_chain_headers(&self) -> std::result::Result<Vec<BlockHeader>, ChainViewError> {
            Ok(Vec::new())
        }
        fn active_chain_blocks(&self) -> std::result::Result<Vec<Arc<Block>>, ChainViewError> {
            Ok(Vec::new())
        }
        fn block(&self, _hash: &Hash256) -> std::result::Result<Arc<Block>, ChainViewError> {
            Err(ChainViewError::BlockNotFound(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn contains(&self, _hash: &Hash256) -> bool {
            false
        }
        fn height(&self, _hash: &Hash256) -> std::result::Result<BlockHeight, ChainViewError> {
            Err(ChainViewError::BlockNotFound(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn chain_work(&self, _hash: &Hash256) -> std::result::Result<u128, ChainViewError> {
            Err(ChainViewError::BlockNotFound(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn locator(
            &self,
            _start: Option<&Hash256>,
        ) -> std::result::Result<Vec<Hash256>, ChainViewError> {
            Ok(Vec::new())
        }
        fn tips(&self) -> Vec<Hash256> {
            Vec::new()
        }
        fn side_chains(&self) -> std::result::Result<Vec<Vec<Hash256>>, ChainViewError> {
            Ok(Vec::new())
        }
        fn forks(&self) -> std::result::Result<Vec<Vec<Hash256>>, ChainViewError> {
            Ok(Vec::new())
        }
        fn common_ancestor(
            &self,
            _a: &Hash256,
            _b: &Hash256,
        ) -> std::result::Result<Hash256, ChainViewError> {
            Err(ChainViewError::InvalidAncestor(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn ancestor(
            &self,
            _hash: &Hash256,
            _height: BlockHeight,
        ) -> std::result::Result<Hash256, ChainViewError> {
            Err(ChainViewError::InvalidAncestor(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn path_to_root(
            &self,
            _hash: &Hash256,
        ) -> std::result::Result<Vec<Hash256>, ChainViewError> {
            Err(ChainViewError::InvalidPath("not implemented".into()))
        }
        fn path_between(
            &self,
            _ancestor: &Hash256,
            _descendant: &Hash256,
        ) -> std::result::Result<Vec<Hash256>, ChainViewError> {
            Err(ChainViewError::InvalidPath("not implemented".into()))
        }
        fn is_active(&self, _hash: &Hash256) -> std::result::Result<bool, ChainViewError> {
            Ok(false)
        }
        fn is_ancestor(
            &self,
            _ancestor: &Hash256,
            _descendant: &Hash256,
        ) -> std::result::Result<bool, ChainViewError> {
            Ok(false)
        }
        fn is_descendant(
            &self,
            _descendant: &Hash256,
            _ancestor: &Hash256,
        ) -> std::result::Result<bool, ChainViewError> {
            Ok(false)
        }
        fn branch(&self, _hash: &Hash256) -> std::result::Result<Vec<Hash256>, ChainViewError> {
            Ok(Vec::new())
        }
        fn longest_chain(&self) -> std::result::Result<Vec<Hash256>, ChainViewError> {
            Ok(Vec::new())
        }
        fn total_blocks(&self) -> usize {
            0
        }
        fn block_status(
            &self,
            _hash: &Hash256,
        ) -> std::result::Result<BlockStatus, ChainViewError> {
            Err(ChainViewError::BlockNotFound(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn block_children(
            &self,
            _hash: &Hash256,
        ) -> std::result::Result<Vec<Hash256>, ChainViewError> {
            Ok(Vec::new())
        }
        fn block_parent(&self, _hash: &Hash256) -> std::result::Result<Hash256, ChainViewError> {
            Err(ChainViewError::BlockNotFound(Hash256::from_bytes(
                [0u8; 32],
            )))
        }
        fn block_depth(&self, _hash: &Hash256) -> std::result::Result<u64, ChainViewError> {
            Ok(0)
        }
        fn block_confirmations(&self, _hash: &Hash256) -> std::result::Result<u64, ChainViewError> {
            Ok(0)
        }
    }

    struct StubCoinView {
        coins: Mutex<HashMap<(Hash256, u32), Coin>>,
    }

    impl StubCoinView {
        fn new() -> Self {
            Self {
                coins: Mutex::new(HashMap::new()),
            }
        }

        fn insert_coin(&self, coin: Coin) {
            let key = (coin.outpoint.txid, coin.outpoint.index);
            self.coins.lock().unwrap().insert(key, coin);
        }
    }

    impl CoinView for StubCoinView {
        fn get_coin(&self, txid: &Hash256, index: u32) -> ZetaResult<Option<Coin>> {
            Ok(self.coins.lock().unwrap().get(&(*txid, index)).cloned())
        }

        fn have_coin(&self, txid: &Hash256, index: u32) -> ZetaResult<bool> {
            Ok(self.coins.lock().unwrap().contains_key(&(*txid, index)))
        }

        fn add_coin(&self, coin: Coin) -> ZetaResult<()> {
            let key = (coin.outpoint.txid, coin.outpoint.index);
            self.coins.lock().unwrap().insert(key, coin);
            Ok(())
        }

        fn spend_coin(&self, _txid: &Hash256, _index: u32) -> ZetaResult<()> {
            Ok(())
        }

        fn remove_coin(&self, txid: &Hash256, index: u32) -> ZetaResult<Option<Coin>> {
            Ok(self.coins.lock().unwrap().remove(&(*txid, index)))
        }

        fn flush(&self) -> ZetaResult<()> {
            Ok(())
        }

        fn snapshot(&self) -> ZetaResult<Box<dyn zeta_chain::coin_view::CoinSnapshot>> {
            Err(ZetaError::InternalError("snapshot not implemented".into()))
        }
    }

    fn create_coin_view_with_utxo() -> Arc<StubCoinView> {
        let view = Arc::new(StubCoinView::new());
        let outpoint = OutPoint::new(Hash256::from_bytes([1u8; 32]), 0);
        let amount = Amount::new(2000).expect("valid amount");
        let coin = Coin::new(outpoint, amount, BlockHeight::new(90), false, vec![0x02]);
        view.insert_coin(coin);
        view
    }

    fn create_transaction(signature_len: usize) -> Transaction {
        Transaction {
            version: 1,
            inputs: vec![TransactionInput {
                prev_tx_hash: Hash256::from_bytes([1u8; 32]),
                prev_output_index: 0,
                script: vec![0x01],
            }],
            outputs: vec![TransactionOutput {
                value: 2000,
                recipient: Hash256::from_bytes([2u8; 32]),
                script: vec![0x02],
            }],
            lock_time: 0,
            nonce: 0,
            signature: vec![0u8; signature_len],
        }
    }

    fn create_pipeline() -> ValidationPipeline {
        let chain_view = Arc::new(StubChainView) as Arc<dyn ChainView>;
        let coin_view = create_coin_view_with_utxo();
        let repository =
            Arc::new(MemoryTransactionRepository::new()) as Arc<dyn TransactionRepository>;
        let events = Arc::new(MemoryMempoolEventPublisher::new()) as Arc<EventPublisher>;
        ValidationPipelineBuilder::new()
            .with_chain_view(chain_view)
            .with_coin_view(coin_view)
            .with_transaction_repository(repository)
            .with_event_publisher(events)
            .with_config(MempoolConfig {
                min_fee_rate: 0,
                ..Default::default()
            })
            .with_current_height(BlockHeight::new(100))
            .with_current_time(1_000_000)
            .build()
            .expect("pipeline should build")
    }

    #[test]
    fn valid_transaction_is_accepted() {
        let pipeline = create_pipeline();
        let transaction = create_transaction(64);
        let result = pipeline.validate(&transaction);
        assert!(result.is_ok());
        let result = result.unwrap();
        assert!(result.accepted);
        assert_eq!(result.fee, 0);
    }

    #[test]
    fn duplicate_transaction_is_rejected() {
        let chain_view = Arc::new(StubChainView) as Arc<dyn ChainView>;
        let coin_view = Arc::new(StubCoinView::new()) as Arc<dyn CoinView>;
        let repository =
            Arc::new(MemoryTransactionRepository::new()) as Arc<dyn TransactionRepository>;
        let events = Arc::new(MemoryMempoolEventPublisher::new()) as Arc<EventPublisher>;
        let tx = create_transaction(64);
        let txid = compute_txid(&tx);
        repository.save_transaction(txid, tx.clone()).unwrap();
        let pipeline = ValidationPipelineBuilder::new()
            .with_chain_view(chain_view)
            .with_coin_view(coin_view)
            .with_transaction_repository(repository)
            .with_event_publisher(events)
            .with_config(MempoolConfig::default())
            .with_current_height(BlockHeight::new(100))
            .with_current_time(1_000_000)
            .build()
            .unwrap();
        let result = pipeline.validate(&tx);
        assert!(matches!(result, Err(ValidationError::DuplicateTransaction(id)) if id == txid));
    }

    #[test]
    fn invalid_signature_rejected() {
        let pipeline = create_pipeline();
        let transaction = create_transaction(32);
        let result = pipeline.validate(&transaction);
        assert!(matches!(result, Err(ValidationError::InvalidSignature(_))));
    }

    #[test]
    fn missing_input_returns_missing_input_error() {
        let chain_view = Arc::new(StubChainView) as Arc<dyn ChainView>;
        let coin_view = Arc::new(StubCoinView::new()) as Arc<dyn CoinView>;
        let repository =
            Arc::new(MemoryTransactionRepository::new()) as Arc<dyn TransactionRepository>;
        let events = Arc::new(MemoryMempoolEventPublisher::new()) as Arc<EventPublisher>;
        let pipeline = ValidationPipelineBuilder::new()
            .with_chain_view(chain_view)
            .with_coin_view(coin_view)
            .with_transaction_repository(repository)
            .with_event_publisher(events)
            .with_config(MempoolConfig::default())
            .with_current_height(BlockHeight::new(100))
            .with_current_time(1_000_000)
            .build()
            .unwrap();
        let transaction = create_transaction(64);
        let result = pipeline.validate(&transaction);
        assert!(matches!(result, Err(ValidationError::MissingInput { .. })));
    }

    #[test]
    fn timelock_rejected_when_lock_time_in_future() {
        let pipeline = create_pipeline();
        let mut transaction = create_transaction(64);
        transaction.lock_time = 2_000_000;
        let result = pipeline.validate(&transaction);
        assert!(matches!(result, Err(ValidationError::TimelockViolation(_))));
    }

    #[test]
    fn policy_rejection_is_reported() {
        let chain_view = Arc::new(StubChainView) as Arc<dyn ChainView>;
        let coin_view = create_coin_view_with_utxo();
        let repository =
            Arc::new(MemoryTransactionRepository::new()) as Arc<dyn TransactionRepository>;
        let events = Arc::new(MemoryMempoolEventPublisher::new()) as Arc<EventPublisher>;
        let config = MempoolConfig {
            min_fee_rate: 5000,
            ..Default::default()
        };
        let pipeline = ValidationPipelineBuilder::new()
            .with_chain_view(chain_view)
            .with_coin_view(coin_view)
            .with_transaction_repository(repository)
            .with_event_publisher(events)
            .with_config(config)
            .with_current_height(BlockHeight::new(100))
            .with_current_time(1_000_000)
            .build()
            .unwrap();
        let transaction = create_transaction(64);
        let result = pipeline.validate(&transaction);
        assert!(matches!(
            result,
            Err(ValidationError::InvalidFee(_)) | Err(ValidationError::PolicyViolation(_, _))
        ));
    }

    #[test]
    fn custom_validator_runs_at_pipeline_end() {
        let chain_view = Arc::new(StubChainView) as Arc<dyn ChainView>;
        let coin_view = create_coin_view_with_utxo();
        let repository =
            Arc::new(MemoryTransactionRepository::new()) as Arc<dyn TransactionRepository>;
        let events = Arc::new(MemoryMempoolEventPublisher::new()) as Arc<EventPublisher>;
        let executed = Arc::new(Mutex::new(Vec::new()));
        struct MarkerValidator {
            executed: Arc<Mutex<Vec<ValidationStage>>>,
        }
        impl TransactionValidator for MarkerValidator {
            fn stage(&self) -> ValidationStage {
                ValidationStage::Policy
            }
            fn validate(
                &self,
                _context: &ValidationContext,
                _transaction: &Transaction,
                _result: &mut ValidationResult,
            ) -> ValidationResultType<()> {
                self.executed.lock().unwrap().push(ValidationStage::Policy);
                Ok(())
            }
        }
        let pipeline = ValidationPipelineBuilder::new()
            .with_chain_view(chain_view)
            .with_coin_view(coin_view)
            .with_transaction_repository(repository)
            .with_event_publisher(events)
            .with_config(MempoolConfig {
                min_fee_rate: 0,
                ..Default::default()
            })
            .with_current_height(BlockHeight::new(100))
            .with_current_time(1_000_000)
            .add_validator(Box::new(MarkerValidator {
                executed: executed.clone(),
            }))
            .build()
            .unwrap();
        let transaction = create_transaction(64);
        let _ = pipeline.validate(&transaction);
        assert_eq!(*executed.lock().unwrap(), vec![ValidationStage::Policy]);
    }

    #[test]
    fn validation_pipeline_is_thread_safe() {
        let pipeline = Arc::new(create_pipeline());
        let transaction = Arc::new(create_transaction(64));
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let pipeline = Arc::clone(&pipeline);
                let transaction = Arc::clone(&transaction);
                thread::spawn(move || pipeline.validate(&transaction).is_ok())
            })
            .collect();
        for handle in handles {
            assert!(handle.join().unwrap());
        }
    }
}
