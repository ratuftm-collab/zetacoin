# Fork Manager

The fork manager is responsible for comparing competing chain branches and determining when the active tip should switch.

## Responsibilities

- Detect whether a candidate block extends the current best chain or creates a new fork.
- Compare cumulative chain work values between competing tips.
- Find the common ancestor between two branches for reorganization.
- Drive chain selection when a stronger fork is discovered.

## Design Decisions

- The fork manager is exposed as a trait so alternative branch selection policies can be substituted.
- The default implementation selects chains purely by total work, which is the simplest workable policy for a proof-of-work engine.
- Common ancestor traversal is implemented against the block index, ensuring the manager remains storage-agnostic.

## Future Extension Points

- Support alternate fork resolution rules such as checkpointed finality or weak subjectivity.
- Add heuristics for tie-breaking and stale branch pruning.
- Enhance chain work calculation to use a precise 256-bit arithmetic model.
