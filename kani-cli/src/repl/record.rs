use crate::error::CliError;
use crate::repl::{har, resolve, test_cmd};

pub fn run(
    file: &str,
    endpoint: &str,
    inputs: &resolve::Inputs,
    output: &str,
) -> Result<(), CliError> {
    run_with(file, endpoint, inputs, output, test_cmd::http_client()?)
}

pub fn run_with(
    file: &str,
    endpoint: &str,
    inputs: &resolve::Inputs,
    output: &str,
    http: kani_core::http::SmartClient,
) -> Result<(), CliError> {
    let (ext, ep, endpoint) = test_cmd::load_endpoint(file, endpoint)?;
    let resolved = resolve::resolve(&ext, &ep, &endpoint, inputs)?;
    let url = resolved.url();

    println!("Fetching: {url}");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| CliError::Other(format!("runtime: {e}")))?;

    let body = runtime.block_on(async {
        let mut state = test_cmd::host_state_with(&ext, resolved.preferences, http)?;
        kani_core::evaluator::shared::fetch_body(&mut state, &resolved.request)
            .await
            .map_err(CliError::Other)
    })?;

    let mime = match ep.response_type {
        crate::yaml::schema::ResponseType::Json => "application/json",
        crate::yaml::schema::ResponseType::Html => "text/html",
    };
    println!("Recorded {} byte(s) as {mime}", body.len());

    let har_doc = har::Har {
        log: har::HarLog {
            entries: vec![har::HarEntry {
                request: har::HarRequest {
                    method: ep.method.to_uppercase(),
                    url,
                },
                response: har::HarResponse {
                    status: 200,
                    content: har::HarContent {
                        mime_type: mime.to_string(),
                        text: Some(body),
                    },
                },
            }],
        },
    };

    let json =
        serde_json::to_string_pretty(&har_doc).map_err(|e| CliError::Other(e.to_string()))?;
    std::fs::write(output, json)?;
    println!("Recorded to {output}");
    Ok(())
}
