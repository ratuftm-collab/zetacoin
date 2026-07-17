use serde_json::json;

#[test]
fn rpc_body_serialization_getblockcount() {
    let body = json!({"jsonrpc":"2.0","id":"zeta-wallet","method":"getblockcount","params":[]} );
    assert_eq!(body.get("method").unwrap(), "getblockcount");
    assert!(body.get("params").unwrap().is_array());
}

#[test]
fn rpc_body_serialization_sendrawtx() {
    let raw = "deadbeef";
    let body =
        json!({"jsonrpc":"2.0","id":"zeta-wallet","method":"sendrawtransaction","params":[raw]} );
    assert_eq!(body.get("method").unwrap(), "sendrawtransaction");
    let params = body.get("params").unwrap().as_array().unwrap();
    assert_eq!(params[0].as_str().unwrap(), raw);
}
