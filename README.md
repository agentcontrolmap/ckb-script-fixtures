# ckb-script-fixtures

Executable fixtures for review findings about CKB scripts. Each fixture runs a **naive** and a **hardened** version of a rule in the real CKB script verifier (`ckb-testtool`), so a reader can see the problem and the fix in one `cargo test` run.

This is not a scanner, not an audit and not a security framework. The lock script in `escrow/` is a **toy written for this repository**. It is not the code of any project. A fixture shows how CKB transaction rules behave for that toy; it says nothing about the security of any deployed contract.

## Fixtures (escrow semantics)

| # | Scenario | naive lock | hardened lock |
|---|---|---|---|
| A | Release: two cells with the same lock args in one transaction, only one is "approved" | accepts | rejects (code 13) |
| B1 | Refund with `since = 0` | accepts | rejects |
| B2 | Refund with absolute block number 999, deadline 1000 | accepts | rejects |
| B3 | Refund with absolute block number 1000 | accepts | accepts |
| B4 | Refund with the relative flag set | accepts | rejects (code 30) |
| B5 | Refund with a timestamp metric | accepts | rejects (code 30) |
| C | Refund paying 400 of 1000 (the 600 difference becomes fee for the miner) | accepts | rejects (code 32) |
| D | Anyone creates a cell with the escrow lock, deadline 0 and "approved" state | accepted: no script validates creation | not applicable |
| M1a | Milestone release of 20 of 300 CKB: the recipient output is below its own 42 CKB minimum (the test lock; a standard secp256k1 lock needs 61 CKB) | accepts | rejects (code 40) |
| M1b | Milestone release of 200 of 300 CKB: the remainder (100 CKB) is below the escrow cell's own 115 CKB minimum | accepts | rejects (code 41) |
| M1 control | Milestone release of 60 of 300 CKB | accepts | accepts |
| M1 group | Milestone release from a group of two escrow cells, the second one not approved (the milestone path checks every cell in both versions, unlike fixture A) | rejects (code 10) | rejects (code 10) |
| control | One approved cell, normal release | accepts | accepts |

Results for A to D come from a run of exactly these sources in a private repository (all 5 tests passed). The workflow in this repository re-runs them on every push; see the Actions tab. The M1 rows were run in GitHub Actions on branch m1-min-capacity (run 48009416928): all 5 M1 tests passed and the output matches the table; the Actions tab has the log.

### About M1

`ckb-testtool` runs only the scripts. The node also checks that every output holds at least its own occupied capacity (its `CapacityVerifier` uses `CellOutput::is_lack_of_capacity`). `tests/tests/min_capacity.rs` calls that same function on the transaction outputs and prints the result next to the script result, so a reader sees both: the naive lock accepts the split, the node rule would reject it, the hardened lock rejects it first. The minimums quoted (115 CKB and 42 CKB) are computed by a test in the same file. No node is started: running the same transactions on a local dev chain is still planned.

## What these fixtures do NOT show

- Anything about a real deployed contract.
- That the hardened lock is complete. It is a minimal fix for the listed cases only.
- Behaviour on mainnet or on a live dev chain (planned, see below).

## Run it

```
rustup target add riscv64imac-unknown-none-elf
cd escrow
RUSTFLAGS="-C link-arg=-s" cargo build --release --target riscv64imac-unknown-none-elf
cd ../tests
ESCROW_BIN=../escrow/target/riscv64imac-unknown-none-elf/release/escrow cargo test --release -- --nocapture --test-threads=1
```

The exact environment variables for the C toolchain are in `.github/workflows/test.yml`.

## Planned

- The minimum-capacity case (M1) run on a local dev chain with a real node. The in-process version is in the table above.
- A fixture for a feed-timestamp upper-bound scenario, only if a standalone reproduction is possible from public source.
- One further public CKB script, tested with its owner's consent. Negative results are published too.

Background: CKB RFC 0017 (transaction valid since), RFC 0022 (transaction structure).

## License

MIT, see `LICENSE`.
