use std::fmt;

/// Reward policy for block subsidy and emission.
pub trait RewardPolicy: Send + Sync {
    /// Return the reward for a block at the given height.
    fn block_reward(&self, height: u64) -> u64;

    /// Return the coin supply issued through the given height.
    fn total_supply(&self, height: u64) -> u64;
}

/// A vanilla halving schedule similar to Bitcoin.
#[derive(Clone, Debug)]
pub struct HalvingSchedule {
    /// Initial subsidy for the genesis era.
    pub initial_reward: u64,
    /// Number of blocks between halving events.
    pub halving_interval: u64,
}

impl HalvingSchedule {
    /// Create a new schedule with the given initial reward and interval.
    pub fn new(initial_reward: u64, halving_interval: u64) -> Self {
        Self {
            initial_reward,
            halving_interval,
        }
    }
}

impl RewardPolicy for HalvingSchedule {
    fn block_reward(&self, height: u64) -> u64 {
        let era = height / self.halving_interval;
        if era >= 64 {
            return 0;
        }
        self.initial_reward >> era as u32
    }

    fn total_supply(&self, height: u64) -> u64 {
        let mut supply = 0u64;
        for block_height in 0..=height {
            supply = supply.saturating_add(self.block_reward(block_height));
        }
        supply
    }
}

impl fmt::Display for HalvingSchedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HalvingSchedule(initial_reward={}, halving_interval={})",
            self.initial_reward, self.halving_interval
        )
    }
}

/// Simple reward calculator for the mining engine.
pub struct RewardCalculator {
    policy: Box<dyn RewardPolicy>,
}

impl RewardCalculator {
    /// Create a new reward calculator from the provided policy.
    pub fn new(policy: Box<dyn RewardPolicy>) -> Self {
        Self { policy }
    }

    /// Calculate the reward for a block at the provided height.
    pub fn reward(&self, height: u64) -> u64 {
        self.policy.block_reward(height)
    }

    /// Calculate the total supply at the provided height.
    pub fn total_supply(&self, height: u64) -> u64 {
        self.policy.total_supply(height)
    }
}
