// M1: minimum-capacity case for a milestone release.
//
// A milestone release pays `amount` to the recipient and keeps the rest in one escrow cell.
// Every output of a transaction must hold at least its own occupied capacity; the node
// checks this in its CapacityVerifier with `CellOutput::is_lack_of_capacity`, which is the
// same function this test calls. ckb-testtool runs only the scripts, so the test applies
// that node rule by hand next to the script result. It is not a run on a live node.
use ckb_testtool::{
    ckb_types::{
        bytes::Bytes,
        core::{Capacity, TransactionBuilder},
        packed::*,
        prelude::*,
    },
    context::Context,
};

const MAX_CYCLES: u64 = 10_000_000;
const DEADLINE: u64 = 1000;
const CKB: u64 = 100_000_000;

fn env() -> (Context, OutPoint, CellDep) {
    let path = std::env::var("ESCROW_BIN").expect("ESCROW_BIN not set");
    let bin = std::fs::read(path).expect("cannot read escrow binary");
    let mut ctx = Context::default();
    let op = ctx.deploy_cell(Bytes::from(bin));
    let dep = CellDep::new_builder().out_point(op.clone()).build();
    (ctx, op, dep)
}

fn dummy_lock(tag: u8) -> Script {
    Script::new_builder()
        .args(Bytes::from(vec![tag]).pack())
        .build()
}

fn lock_args(mode: u8, recipient: &Script, refund: &Script, deadline: u64) -> Bytes {
    let mut v = vec![mode];
    v.extend_from_slice(recipient.calc_script_hash().as_slice());
    v.extend_from_slice(refund.calc_script_hash().as_slice());
    v.extend_from_slice(&deadline.to_le_bytes());
    Bytes::from(v)
}

fn out(lock: &Script, cap: u64) -> CellOutput {
    CellOutput::new_builder()
        .capacity(cap)
        .lock(lock.clone())
        .build()
}

struct Outcome {
    script: Result<(), String>,
    // true when at least one output is below its own occupied capacity
    node_rule_rejects: bool,
}

// one escrow cell of `total` shannons (state byte = approved) is split into
// `amount` for the recipient and the remainder in a new escrow cell
fn milestone(mode: u8, total: u64, amount: u64) -> Outcome {
    let (mut ctx, op, dep) = env();
    let recip = dummy_lock(1);
    let refund = dummy_lock(2);
    let lock = ctx
        .build_script(&op, lock_args(mode, &recip, &refund, DEADLINE))
        .unwrap();

    let input_op = ctx.create_cell(
        CellOutput::new_builder()
            .capacity(total)
            .lock(lock.clone())
            .build(),
        Bytes::from(vec![1u8]),
    );
    let input = CellInput::new_builder().previous_output(input_op).build();

    let outputs = vec![out(&recip, amount), out(&lock, total - amount)];
    let datas = vec![Bytes::new(), Bytes::from(vec![1u8])];

    let mut witness = vec![2u8];
    witness.extend_from_slice(&amount.to_le_bytes());

    let node_rule_rejects = outputs.iter().zip(datas.iter()).any(|(o, d)| {
        o.is_lack_of_capacity(Capacity::bytes(d.len()).unwrap())
            .unwrap()
    });

    let tx = TransactionBuilder::default()
        .cell_dep(dep)
        .input(input)
        .outputs(outputs)
        .outputs_data(datas.iter().map(|d| d.pack()).collect::<Vec<_>>())
        .witness(Bytes::from(witness).pack())
        .build();
    let tx = ctx.complete_tx(tx);
    let script = ctx
        .verify_tx(&tx, MAX_CYCLES)
        .map(|_| ())
        .map_err(|e| format!("{:?}", e));
    Outcome {
        script,
        node_rule_rejects,
    }
}

fn report(name: &str, mode: u8, o: &Outcome, expect_script_ok: bool, expect_node_rejects: bool) {
    let label = if mode == 0 { "naive" } else { "hardened" };
    let got = match &o.script {
        Ok(()) => "ACCEPTED".to_string(),
        Err(e) => format!("REJECTED ({})", e.chars().take(300).collect::<String>()),
    };
    let node = if o.node_rule_rejects {
        "node rule: an output is below its occupied capacity (node would reject)"
    } else {
        "node rule: all outputs meet their occupied capacity"
    };
    println!("RESULT | {} | {} | script {} | {}", name, label, got, node);
    assert_eq!(o.script.is_ok(), expect_script_ok, "{} {} script", name, label);
    assert_eq!(
        o.node_rule_rejects, expect_node_rejects,
        "{} {} node rule",
        name, label
    );
}

// the escrow cell holds 300 CKB; its own minimum is 115 CKB (8 capacity + 106 lock + 1 data),
// the recipient cell (a 1-byte-args lock, no data) needs at least 42 CKB

#[test]
fn m1_control_both_outputs_large_enough() {
    for mode in [0u8, 1u8] {
        let o = milestone(mode, 300 * CKB, 60 * CKB);
        report("M1 control: 60 of 300 CKB", mode, &o, true, false);
    }
}

#[test]
fn m1_recipient_output_below_minimum() {
    for mode in [0u8, 1u8] {
        let o = milestone(mode, 300 * CKB, 20 * CKB);
        // naive accepts although the node would reject; hardened rejects with code 40
        report(
            "M1 milestone of 20 CKB (recipient output below 42 CKB)",
            mode,
            &o,
            mode == 0,
            true,
        );
    }
}

#[test]
fn m1_remainder_below_minimum() {
    for mode in [0u8, 1u8] {
        let o = milestone(mode, 300 * CKB, 200 * CKB);
        // remainder 100 CKB is below the escrow cell's own 115 CKB; hardened rejects with code 41
        report(
            "M1 milestone of 200 of 300 CKB (remainder below 115 CKB)",
            mode,
            &o,
            mode == 0,
            true,
        );
    }
}

// the minimums quoted in the comments above, computed with the node's own function
#[test]
fn m1_documented_minimums_are_correct() {
    let recip = dummy_lock(1);
    let refund = dummy_lock(2);
    let escrow_lock = Script::new_builder()
        .args(Bytes::from(lock_args(1, &recip, &refund, DEADLINE)).pack())
        .build();
    let escrow_min = out(&escrow_lock, 0)
        .occupied_capacity(Capacity::bytes(1).unwrap())
        .unwrap()
        .as_u64();
    let recipient_min = out(&recip, 0)
        .occupied_capacity(Capacity::bytes(0).unwrap())
        .unwrap()
        .as_u64();
    println!("RESULT | minimums | escrow cell {} CKB | recipient cell {} CKB", escrow_min / CKB, recipient_min / CKB);
    assert_eq!(escrow_min, 115 * CKB);
    assert_eq!(recipient_min, 42 * CKB);
}

// A group of two escrow cells where only the first is approved. Fixture A shows that the
// release path of the naive lock accepts this; the milestone path checks every cell of the
// group in both modes, so both versions reject (code 10). Outputs are large enough, so the
// node's capacity rule has nothing to say here.
#[test]
fn m1_group_second_cell_not_approved() {
    for mode in [0u8, 1u8] {
        let (mut ctx, op, dep) = env();
        let recip = dummy_lock(1);
        let refund = dummy_lock(2);
        let lock = ctx
            .build_script(&op, lock_args(mode, &recip, &refund, DEADLINE))
            .unwrap();
        let mk = |ctx: &mut Context, state: u8| {
            let o = ctx.create_cell(
                CellOutput::new_builder()
                    .capacity(300 * CKB)
                    .lock(lock.clone())
                    .build(),
                Bytes::from(vec![state]),
            );
            CellInput::new_builder().previous_output(o).build()
        };
        let a = mk(&mut ctx, 1);
        let b = mk(&mut ctx, 0);
        let amount = 60 * CKB;
        let outputs = vec![out(&recip, amount), out(&lock, 600 * CKB - amount)];
        let datas = vec![Bytes::new(), Bytes::from(vec![1u8])];
        let node_rule_rejects = outputs.iter().zip(datas.iter()).any(|(o, d)| {
            o.is_lack_of_capacity(Capacity::bytes(d.len()).unwrap())
                .unwrap()
        });
        let mut witness = vec![2u8];
        witness.extend_from_slice(&amount.to_le_bytes());
        let tx = TransactionBuilder::default()
            .cell_dep(dep)
            .input(a)
            .input(b)
            .outputs(outputs)
            .outputs_data(datas.iter().map(|d| d.pack()).collect::<Vec<_>>())
            .witness(Bytes::from(witness).pack())
            .witness(Bytes::new().pack())
            .build();
        let tx = ctx.complete_tx(tx);
        let script = ctx
            .verify_tx(&tx, MAX_CYCLES)
            .map(|_| ())
            .map_err(|e| format!("{:?}", e));
        let o = Outcome {
            script,
            node_rule_rejects,
        };
        report(
            "M1 milestone, 2nd cell of the group NOT approved",
            mode,
            &o,
            false,
            false,
        );
    }
}
