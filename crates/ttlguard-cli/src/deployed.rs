use serde_json::{json, Value};
use std::process::{Command, ExitCode};
use stellar_strkey::Contract as StrkeyContract;
use stellar_xdr::{
    ContractDataDurability, ContractExecutable, ContractId, Hash, LedgerEntryData, LedgerKey,
    LedgerKeyContractCode, LedgerKeyContractData, Limits, ReadXdr, ScAddress, ScVal, WriteXdr,
};

fn rpc_call(rpc_url: &str, method: &str, params: Value) -> Result<Value, String> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    })
    .to_string();

    let output = Command::new("curl")
        .args([
            "-sS",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-d",
            &body,
            rpc_url,
        ])
        .output()
        .map_err(|e| format!("failed to execute curl: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("RPC request failed: {stderr}"));
    }

    let resp: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("invalid JSON from RPC: {e}"))?;
    if let Some(err) = resp.get("error") {
        return Err(format!("RPC error: {err}"));
    }
    resp.get("result")
        .cloned()
        .ok_or_else(|| "missing `result` in RPC response".to_string())
}

pub fn run_check_deployed(
    contract_id: &str,
    rpc_url: &str,
    warn_threshold: u32,
    ci: bool,
) -> ExitCode {
    let parsed_id = match StrkeyContract::from_string(contract_id) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Invalid Soroban contract ID `{contract_id}`: {e}");
            return ExitCode::from(2);
        }
    };

    let latest = match rpc_call(rpc_url, "getLatestLedger", json!({})) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed to query getLatestLedger from {rpc_url}: {e}");
            return ExitCode::from(2);
        }
    };
    let current_seq = latest
        .get("sequence")
        .and_then(|s| s.as_u64())
        .unwrap_or(0) as u32;

    println!("TTLGuard Deployed Contract Check");
    println!("  Contract ID:    {contract_id}");
    println!("  RPC URL:        {rpc_url}");
    println!("  Latest Ledger:  {current_seq}");

    let instance_key = LedgerKey::ContractData(LedgerKeyContractData {
        contract: ScAddress::Contract(ContractId(Hash(parsed_id.0))),
        key: ScVal::LedgerKeyContractInstance,
        durability: ContractDataDurability::Persistent,
    });
    let instance_key_b64 = match instance_key.to_xdr_base64(Limits::none()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to encode instance LedgerKey: {e}");
            return ExitCode::from(2);
        }
    };

    let entries_res = match rpc_call(
        rpc_url,
        "getLedgerEntries",
        json!({ "keys": [instance_key_b64] }),
    ) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed to query ContractInstance: {e}");
            return ExitCode::from(2);
        }
    };

    let mut has_risk = false;
    let mut wasm_hash: Option<Hash> = None;

    if let Some(entry) = entries_res
        .get("entries")
        .and_then(|e| e.as_array())
        .and_then(|arr| arr.first())
    {
        let live_until = entry
            .get("liveUntilLedgerSeq")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let ttl = live_until.saturating_sub(current_seq);
        let days = (ttl as f64 * 5.0) / 86_400.0;
        let status = if live_until < current_seq {
            has_risk = true;
            "EXPIRED/ARCHIVED"
        } else if ttl < warn_threshold {
            has_risk = true;
            "LOW_TTL"
        } else {
            "OK"
        };
        println!(
            "  Instance TTL:   {ttl} ledgers (~{days:.1} days, liveUntil={live_until}) [{status}]"
        );

        if let Some(xdr_b64) = entry.get("xdr").and_then(|v| v.as_str()) {
            if let Ok(LedgerEntryData::ContractData(cd)) =
                LedgerEntryData::from_xdr_base64(xdr_b64, Limits::none())
            {
                if let ScVal::ContractInstance(inst) = cd.val {
                    if let ContractExecutable::Wasm(h) = inst.executable {
                        wasm_hash = Some(h);
                    }
                }
            }
        }
    } else {
        println!("  Instance TTL:   NOT FOUND / ARCHIVED on {rpc_url}");
        has_risk = true;
    }

    if let Some(hash) = wasm_hash {
        let code_key = LedgerKey::ContractCode(LedgerKeyContractCode { hash });
        if let Ok(code_key_b64) = code_key.to_xdr_base64(Limits::none()) {
            if let Ok(code_res) = rpc_call(
                rpc_url,
                "getLedgerEntries",
                json!({ "keys": [code_key_b64] }),
            ) {
                if let Some(entry) = code_res
                    .get("entries")
                    .and_then(|e| e.as_array())
                    .and_then(|arr| arr.first())
                {
                    let live_until = entry
                        .get("liveUntilLedgerSeq")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    let ttl = live_until.saturating_sub(current_seq);
                    let days = (ttl as f64 * 5.0) / 86_400.0;
                    let status = if live_until < current_seq {
                        has_risk = true;
                        "EXPIRED/ARCHIVED"
                    } else if ttl < warn_threshold {
                        has_risk = true;
                        "LOW_TTL"
                    } else {
                        "OK"
                    };
                    println!(
                        "  WASM Code TTL:  {ttl} ledgers (~{days:.1} days, liveUntil={live_until}) [{status}]"
                    );
                } else {
                    println!("  WASM Code TTL:  NOT FOUND / ARCHIVED");
                    has_risk = true;
                }
            }
        }
    }

    if ci && has_risk {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
