use crate::banks::federal::{EDGE_FAMILY, clean_edge};
use crate::banks::{Layout, Variant, lines};

const LAYOUT: Layout = Layout {
    rows: lines::edge_rows,
    ..EDGE_FAMILY
};

pub const DEFAULT: Variant = Variant {
    bank: "csb",
    name: "default",
    mail_subjects: &["Credit Card Statement"],
    mail_body: &[],
    layout: Some(LAYOUT),
};

pub const EDGE: Variant = Variant {
    bank: "csb",
    name: "edge",
    mail_subjects: &["Edge CSB Bank RuPay Credit Card Statement"],
    mail_body: &[],
    layout: Some(Layout {
        clean: |raw| clean_edge(raw, &[]),
        ..LAYOUT
    }),
};
