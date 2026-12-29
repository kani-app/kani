use crate::error::CliError;
use crate::yaml::model::{ValidatedEndpoint, ValidatedExtension};
use kani_shared::types::{ActiveFilter, FilterState};
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct Inputs {
    pub args: Vec<String>,
    pub filters: Vec<String>,
    pub prefs: Vec<String>,
}

/// The request an endpoint would actually send, before hooks run.
pub struct ResolvedRequest {
    pub request: kani_shared::ast::RequestDef,
    pub filters: Vec<ActiveFilter>,
    pub preferences: HashMap<String, String>,
}

impl ResolvedRequest {
    /// The URL with query parameters appended, as it would go on the wire.
    pub fn url(&self) -> String {
        if self.request.queries.is_empty() {
            return self.request.url.clone();
        }
        let query = self
            .request
            .queries
            .iter()
            .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        format!("{}?{}", self.request.url, query)
    }
}

/// Percent-encodes a query component, leaving `[` and `]` as sources write them.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'[' | b']' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Each filter's declared default, as the host would apply it when the caller
/// supplies none. A request built without these does not match what the server
/// sends, which is how a wrong filter shape reaches production unnoticed.
pub fn default_filters(ext: &ValidatedExtension) -> Vec<ActiveFilter> {
    use crate::yaml::schema::FilterDefault;

    ext.filters
        .iter()
        .filter_map(|f| {
            let state = match f.default.as_ref()? {
                FilterDefault::Bool(b) => FilterState::Checkbox(*b),
                FilterDefault::Option { name, value } => FilterState::Selection {
                    name: name.clone(),
                    value: value.clone(),
                },
                FilterDefault::Text(t) => FilterState::TextInput(t.clone()),
            };
            Some(ActiveFilter {
                filter_name: f.id.clone(),
                state,
            })
        })
        .collect()
}

/// Parse `name=value` overrides. A comma in the value makes it a multiselect,
/// matching how the UI submits repeated options.
pub fn parse_filter_overrides(overrides: &[String]) -> Result<Vec<ActiveFilter>, CliError> {
    overrides
        .iter()
        .map(|raw| {
            let (name, value) = raw.split_once('=').ok_or_else(|| {
                CliError::Other(format!("filter override {raw:?} is not name=value"))
            })?;
            let state = match value {
                "true" | "false" => FilterState::Checkbox(value == "true"),
                v if v.contains(',') => {
                    FilterState::Multiselect(v.split(',').map(str::to_owned).collect())
                }
                v => FilterState::Selection {
                    name: v.to_owned(),
                    value: v.to_owned(),
                },
            };
            Ok(ActiveFilter {
                filter_name: name.to_owned(),
                state,
            })
        })
        .collect()
}

/// Build the request for an endpoint exactly as the running host would, so a
/// dry run and a recording cannot disagree about what goes on the wire.
pub fn resolve(
    ext: &ValidatedExtension,
    ep: &ValidatedEndpoint,
    endpoint_name: &str,
    inputs: &Inputs,
) -> Result<ResolvedRequest, CliError> {
    let mut args: HashMap<String, String> = [
        ("page", "1"),
        ("page_size", "20"),
        ("query", ""),
        ("sort", ""),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .into();
    args.extend(
        parse_pairs("argument", &inputs.args)?
            .into_iter()
            .map(|(name, value)| (kani_shared::request::placeholder_arg(&name), value)),
    );
    let preferences = parse_preferences(ext, &inputs.prefs)?;

    let mut filters = default_filters(ext);
    for override_filter in parse_filter_overrides(&inputs.filters)? {
        filters.retain(|f| f.filter_name != override_filter.filter_name);
        filters.push(override_filter);
    }

    let mut request = kani_yaml::template_args(ep, ext, &args, &preferences)
        .and_then(|values| kani_yaml::build_request(ep, ext, endpoint_name, &values, &filters))
        .map_err(|e| {
            CliError::Other(format!(
                "{e}; arguments are given as name=value, such as manga_id=abc"
            ))
        })?;

    if let Some(p) = &ep.pagination {
        let page: usize = args["page"].parse().unwrap_or(1);
        let offset = match p.offset_type {
            crate::yaml::schema::YamlOffsetType::Page => {
                Some(page.max(1) + p.page_start as usize - 1)
            }
            crate::yaml::schema::YamlOffsetType::Item => {
                Some(page.saturating_sub(1) * p.native_page_size.max(1))
            }
            crate::yaml::schema::YamlOffsetType::Cursor => None,
        };
        if let Some(offset) = offset {
            request.queries.retain(|(k, _)| k != &p.offset_param);
            request
                .queries
                .push((p.offset_param.clone(), offset.to_string()));
        }
    }

    Ok(ResolvedRequest {
        request,
        filters,
        preferences,
    })
}

fn parse_pairs(what: &str, pairs: &[String]) -> Result<HashMap<String, String>, CliError> {
    pairs
        .iter()
        .map(|raw| {
            raw.split_once('=')
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .ok_or_else(|| CliError::Other(format!("{what} {raw:?} is not name=value")))
        })
        .collect()
}

fn parse_preferences(
    ext: &ValidatedExtension,
    given: &[String],
) -> Result<HashMap<String, String>, CliError> {
    let given = parse_pairs("preference", given)?;
    let declared: Vec<&str> = ext.preferences.iter().map(|p| p.key.as_str()).collect();
    if let Some(unknown) = given.keys().find(|k| !declared.contains(&k.as_str())) {
        return Err(CliError::Other(format!(
            "preference {unknown:?} is not declared by this source (declared: {})",
            declared.join(", ")
        )));
    }
    Ok(with_defaults(ext, given))
}

pub(crate) fn default_preferences(ext: &ValidatedExtension) -> HashMap<String, String> {
    with_defaults(ext, HashMap::new())
}

fn with_defaults(
    ext: &ValidatedExtension,
    given: HashMap<String, String>,
) -> HashMap<String, String> {
    let declared = ext
        .preferences
        .iter()
        .map(|p| (p.key.as_str(), p.default.as_str()));
    kani_yaml::effective_preferences(declared, given)
}

/// Run the source's `pre_request` hook over a resolved request, so a dry run can
/// show what actually reaches the wire rather than what was declared.
pub fn apply_pre_request(
    state: &kani_core::wasm::HostState,
    request: &kani_shared::ast::RequestDef,
) -> Result<kani_shared::ast::RequestDef, CliError> {
    let Some(registry) = state.hook_registry.clone() else {
        return Ok(request.clone());
    };

    let mut scriptable = kani_core::scripting::ScriptableRequest {
        method: request.method.clone(),
        url: request.url.clone(),
        headers: request.headers.clone(),
        queries: request.queries.clone(),
        body: request
            .body
            .as_ref()
            .and_then(|b| String::from_utf8(b.bytes.clone()).ok()),
        endpoint_id: request.endpoint_id.clone(),
    };

    let ctx = kani_core::scripting::ScriptableCtx {
        cache_backend: state.ext_cache.clone(),
        cache_namespace: state.ext_cache_namespace.clone(),
        prefs: state.preferences.clone(),
        v8_process: Some(state.v8_process.clone()),
        http: Some(state.http_client.clone()),
        browser_scripts: state.browser_scripts.clone(),
        browser_profile_key: Some(state.browser_profile_key.clone()),
        allowed_host: state.allowed_host.clone(),
        operation_budget: None,
        cache_namespaces: std::sync::Arc::default(),
    };

    tokio::task::block_in_place(|| registry.run_pre_request(&mut scriptable, ctx))
        .map_err(CliError::Other)?;

    let content_type = request.body.as_ref().map(|b| b.content_type.clone());
    Ok(kani_shared::ast::RequestDef {
        body: scriptable.body.map(|text| kani_shared::ast::RequestBody {
            content_type: content_type.unwrap_or_default(),
            bytes: text.into_bytes(),
        }),
        url: scriptable.url,
        method: scriptable.method,
        headers: scriptable.headers,
        queries: scriptable.queries,
        endpoint_id: scriptable.endpoint_id,
    })
}
