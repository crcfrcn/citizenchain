// 从统一注册表生成QR_V1码型和信封字段校验器，禁止手改。 / Generate QR_V1 code type and envelope field checker from the unified registration form, and manual modification is prohibited.

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrKind {
    SignRequest = 1,
    SignResponse = 2,
    UserContact = 3,
    UserTransfer = 4,
    AccountIdCode = 5,
}

impl QrKind {
    pub fn code(self) -> u8 {
        self as u8
    }
}

pub(super) fn validate(
    value: &serde_json::Value,
) -> Result<qr_protocol::QrKindEntry, super::QrParseError> {
    qr_protocol::validate_qr_value(value)
        .map_err(|error| super::QrParseError::BadField(error.to_string()))
}
