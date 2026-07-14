# ADR-002: Integer Amount Policy

## Status
Accepted

## Context
Monetary values must be represented using integers only to avoid rounding and
precision errors. Floating-point operations are not acceptable for on-chain
monetary accounting.

## Decision
Define a SMALLEST_UNIT and UNITS_PER_COIN constants. Keep all arithmetic in
integer space. Expose `Amount` as a wrapper over the smallest unit.

## Consequences
- Accurate arithmetic using integer math.
- Public APIs rely on `Amount` instead of primitives.

## Future Considerations
- If the unit scaling needs to change, update UNITS_PER_COIN and provide
  migration guidance for persisted data.
