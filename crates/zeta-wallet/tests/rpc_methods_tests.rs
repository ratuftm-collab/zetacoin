use serde_json::json;

#[test]
fn rpc_body_getblock_and_header() {
    let hash = "00ff";
    let b1 = json!({"jsonrpc":"2.0","id":"zeta-wallet","method":"getblock","params":[hash]});
    assert_eq!(b1.get("method").unwrap(), "getblock");
    let b2 = json!({"jsonrpc":"2.0","id":"zeta-wallet","method":"getblockheader","params":[hash]});
    assert_eq!(b2.get("method").unwrap(), "getblockheader");
}

#[test]
fn rpc_body_getbalance_and_gettx() {
    let addr = "zeta1";
    let tx = "deadbeef";
    let b = json!({"jsonrpc":"2.0","id":"zeta-wallet","method":"getbalance","params":[addr]});
    assert_eq!(b.get("method").unwrap(), "getbalance");
    let b2 = json!({"jsonrpc":"2.0","id":"zeta-wallet","method":"gettransaction","params":[tx]});
    assert_eq!(b2.get("method").unwrap(), "gettransaction");
}
