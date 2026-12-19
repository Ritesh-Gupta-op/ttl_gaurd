use crate::types::{AccessKind, MethodSummary, StorageAccessSite, StorageClass};
use proc_macro2::Span;
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Expr, ExprMethodCall, ImplItemFn, ItemEnum, ItemImpl, ItemStruct};

#[derive(Default)]
pub(crate) struct ContractVisitor {
    pub contract_struct: Option<String>,
    pub declared_keys: Vec<String>,
    pub methods: Vec<MethodSummary>,
}

impl<'ast> Visit<'ast> for ContractVisitor {
    fn visit_item_struct(&mut self, node: &'ast ItemStruct) {
        let has_contract_attr = node.attrs.iter().any(|a| a.path().is_ident("contract"));
        if has_contract_attr {
            self.contract_struct = Some(node.ident.to_string());
        }
        visit::visit_item_struct(self, node);
    }

    fn visit_item_enum(&mut self, node: &'ast ItemEnum) {
        if node.ident == "DataKey" || node.attrs.iter().any(|a| a.path().is_ident("contracttype")) {
            let is_key_enum = node.ident.to_string().contains("Key")
                || node
                    .variants
                    .iter()
                    .any(|v| v.ident == "Escrow" || v.ident == "Config");
            if is_key_enum {
                for v in &node.variants {
                    let label = match &v.fields {
                        syn::Fields::Unit => v.ident.to_string(),
                        syn::Fields::Unnamed(u) => {
                            let args: Vec<String> = (0..u.unnamed.len())
                                .map(|i| {
                                    if i == 0 {
                                        "id".to_string()
                                    } else {
                                        format!("arg{i}")
                                    }
                                })
                                .collect();
                            format!("{}({})", v.ident, args.join(", "))
                        }
                        syn::Fields::Named(_) => format!("{}(..)", v.ident),
                    };
                    self.declared_keys.push(label);
                }
            }
        }
        visit::visit_item_enum(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast ItemImpl) {
        let is_contractimpl = node.attrs.iter().any(|a| a.path().is_ident("contractimpl"));
        if is_contractimpl {
            for item in &node.items {
                if let syn::ImplItem::Fn(func) = item {
                    self.methods.push(analyze_method(func));
                }
            }
        }
        visit::visit_item_impl(self, node);
    }
}

fn analyze_method(func: &ImplItemFn) -> MethodSummary {
    let name = func.sig.ident.to_string();
    let line = span_line(func.sig.ident.span());
    let mut visitor = MethodBodyVisitor {
        method_name: name.clone(),
        accesses: Vec::new(),
        counter: 0,
    };
    visitor.visit_block(&func.block);
    let has_writes = visitor
        .accesses
        .iter()
        .any(|a| a.access_kind == AccessKind::Write);

    MethodSummary {
        name,
        line,
        accesses: visitor.accesses,
        has_writes,
    }
}

struct MethodBodyVisitor {
    method_name: String,
    accesses: Vec<StorageAccessSite>,
    counter: usize,
}

impl<'ast> Visit<'ast> for MethodBodyVisitor {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        let method_ident = node.method.to_string();
        if let Some(storage_class) = detect_storage_class(&node.receiver) {
            let access_kind = match method_ident.as_str() {
                "get" | "has" => Some(AccessKind::Read),
                "set" | "update" | "remove" => Some(AccessKind::Write),
                "extend_ttl" => Some(AccessKind::ExtendTtl),
                _ => None,
            };

            if let Some(kind) = access_kind {
                let (key_name, is_dynamic) = if storage_class == StorageClass::Instance
                    && kind == AccessKind::ExtendTtl
                {
                    ("Config (instance)".to_string(), false)
                } else if let Some(first_arg) = node.args.first() {
                    normalize_key_expr(first_arg)
                } else {
                    ("unknown".to_string(), true)
                };

                let order = self.counter;
                self.counter += 1;
                self.accesses.push(StorageAccessSite {
                    method: self.method_name.clone(),
                    storage_class,
                    access_kind: kind,
                    key_name,
                    is_dynamic_key: is_dynamic,
                    line: span_line(node.method.span()),
                    order_in_method: order,
                });
            }
        }
        visit::visit_expr_method_call(self, node);
    }
}

fn detect_storage_class(expr: &Expr) -> Option<StorageClass> {
    if let Expr::MethodCall(call) = expr {
        match call.method.to_string().as_str() {
            "persistent" => return Some(StorageClass::Persistent),
            "instance" => return Some(StorageClass::Instance),
            "temporary" => return Some(StorageClass::Temporary),
            _ => {}
        }
    }
    None
}

fn normalize_key_expr(expr: &Expr) -> (String, bool) {
    let stripped = match expr {
        Expr::Reference(r) => &*r.expr,
        other => other,
    };
    let raw = stripped.to_token_stream().to_string();
    let compact = raw.replace(" :: ", "::").replace(" ( ", "(").replace(" )", ")");
    if let Some(rest) = compact.strip_prefix("DataKey::") {
        (rest.to_string(), false)
    } else if compact.contains("::") {
        let short = compact.split("::").last().unwrap_or(&compact).to_string();
        (short, false)
    } else {
        (compact, true)
    }
}

fn span_line(span: Span) -> usize {
    span.start().line
}
