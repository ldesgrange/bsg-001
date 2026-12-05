#[path = "support/fakes.rs"]
mod fakes;

use bsg_001_application::OperationError;
use bsg_001_application::name::query_name;
use bsg_001_domain::DeviceLabel;
use bsg_001_domain::protocol::Opcode;
use fakes::FakeDevice;

const ADDRESS: &str = "AA:BB:CC:DD:EE:FF";

#[tokio::test]
async fn reads_the_name_the_device_holds() {
    let mut device = FakeDevice::storing(ADDRESS).answering(Opcode::QueryName, b"\x31\x00\x04NAME".to_vec());
    assert_eq!(query_name(&mut device).await.unwrap(), Some(DeviceLabel::new("NAME").unwrap()));
}

#[tokio::test]
async fn reads_no_name_when_the_device_holds_an_invalid_one() {
    for reply in [b"\x31\x00\x00".to_vec(), b"\x31\x00\x04AB!D".to_vec(), b"\x31\x00\x04ABC".to_vec(), b"\x31\x00".to_vec()] {
        let mut device = FakeDevice::storing(ADDRESS).answering(Opcode::QueryName, reply.clone());
        assert_eq!(query_name(&mut device).await.unwrap(), None, "{reply:?}");
    }
}

#[tokio::test]
async fn fails_on_a_reply_to_another_query() {
    for reply in [vec![], vec![0x31], b"\xa0\x00\x04NAME".to_vec()] {
        let mut device = FakeDevice::storing(ADDRESS).answering(Opcode::QueryName, reply);
        let error = query_name(&mut device).await.unwrap_err();
        assert!(matches!(error, OperationError::InvalidName), "{error:?}");
    }
}
