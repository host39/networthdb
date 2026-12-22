use crate::banks::Variant;

pub const DEFAULT: Variant = Variant {
    bank: "kotak",
    name: "default",
    mail_subjects: &[],
    mail_body: &[],
    layout: None,
};
