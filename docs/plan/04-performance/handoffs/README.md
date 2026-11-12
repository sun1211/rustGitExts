# Handoff notes (performance plan)

One file per card: `R<phase>-<nn>.md`, in the format of
[`../../01-master-parity/AGENT_PROTOCOL.md`](../../01-master-parity/AGENT_PROTOCOL.md) §5.

Each note for this plan adds two fields:

- **Measurements:** the before/after table from the R0 harness (scenario, repository, machine, median of 3), or
  "measured, no change" with the numbers that justified it (plan rule R1).
- **Shared code touched:** each `packages/*` file changed, and each consumer (desktop, VS Code) checked (plan rule R3).
