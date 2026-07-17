use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

use hyper::server::conn::AddrIncoming;
use hyper::service::{make_service_fn, service_fn};
use hyper::{Body, Request, Response, Server};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::config::RpcConfig;
use crate::context::{RpcContext, RpcMetrics};
use crate::error::{Result, RpcError};
use crate::middleware::{NoOpMiddleware, RpcMiddleware};
use crate::request::parse_request;
use crate::response::{error_response, to_http_response};
use crate::router::RpcRouter;

/// Builder for the RPC server.
pub struct RpcServerBuilder {
    config: RpcConfig,
    context: Option<Arc<RpcContext>>,
    middleware: Option<Arc<dyn RpcMiddleware>>,
    metrics: Option<Arc<RpcMetrics>>,
}

impl Default for RpcServerBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl RpcServerBuilder {
    /// Create a new builder.
    pub fn new() -> Self {
        Self {
            config: RpcConfig::builder().build(),
            context: None,
            middleware: None,
            metrics: None,
        }
    }

    /// Set the RPC configuration.
    pub fn config(mut self, config: RpcConfig) -> Self {
        self.config = config;
        self
    }

    /// Set the RPC context with provider dependencies.
    pub fn context(mut self, context: Arc<RpcContext>) -> Self {
        self.context = Some(context);
        self
    }

    /// Set the request middleware.
    pub fn middleware(mut self, middleware: Arc<dyn RpcMiddleware>) -> Self {
        self.middleware = Some(middleware);
        self
    }

    /// Set the request metrics collector.
    pub fn metrics(mut self, metrics: Arc<RpcMetrics>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Build the RPC server instance.
    pub fn build(self) -> Result<RpcServer> {
        let context = self
            .context
            .ok_or_else(|| RpcError::InternalError("missing RPC context".into()))?;
        let middleware = self.middleware.unwrap_or_else(|| Arc::new(NoOpMiddleware));
        let metrics = self
            .metrics
            .unwrap_or_else(|| Arc::new(RpcMetrics::default()));

        Ok(RpcServer {
            config: self.config,
            context,
            middleware,
            metrics,
        })
    }
}

/// Handle to a running RPC server.
pub struct RpcServerHandle {
    pub address: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    join_handle: JoinHandle<Result<()>>,
}

impl RpcServerHandle {
    /// Shutdown the RPC server and wait for it to finish.
    pub async fn shutdown(mut self) -> Result<()> {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        self.join_handle
            .await
            .map_err(|error| RpcError::InternalError(error.to_string()))?
    }
}

/// JSON-RPC HTTP server for ZetaCoin.
pub struct RpcServer {
    config: RpcConfig,
    context: Arc<RpcContext>,
    middleware: Arc<dyn RpcMiddleware>,
    metrics: Arc<RpcMetrics>,
}

impl RpcServer {
    /// Create a new builder.
    pub fn builder() -> RpcServerBuilder {
        RpcServerBuilder::new()
    }

    async fn handle_request(
        request: Request<Body>,
        router: Arc<RpcRouter>,
        middleware: Arc<dyn RpcMiddleware>,
        metrics: Arc<RpcMetrics>,
        max_body_size: usize,
    ) -> Response<Body> {
        metrics.inc_total_requests();

        if request.method() != hyper::Method::POST || request.uri().path() != "/" {
            return error_response(
                hyper::StatusCode::METHOD_NOT_ALLOWED,
                "only POST / is supported",
            );
        }

        if let Err(error) = middleware.authorize(&request) {
            let response =
                crate::jsonrpc::JsonRpcResponse::error(&error, Some(serde_json::Value::Null));
            return match to_http_response(&response) {
                Ok(response) => response,
                Err(_) => error_response(
                    hyper::StatusCode::INTERNAL_SERVER_ERROR,
                    "failed to serialize error",
                ),
            };
        }

        let mut succeeded = true;
        let response_payload = match parse_request(request, max_body_size).await {
            Ok(message) => match message {
                crate::jsonrpc::JsonRpcMessage::Single(request) => {
                    let response = router.route(request).await;
                    if response.id.is_none() {
                        return match Response::builder()
                            .status(hyper::StatusCode::NO_CONTENT)
                            .body(Body::empty())
                        {
                            Ok(response) => response,
                            Err(_) => Response::new(Body::empty()),
                        };
                    }
                    succeeded = response.error.is_none();
                    match serde_json::to_value(response) {
                        Ok(value) => Some(value),
                        Err(_) => {
                            succeeded = false;
                            None
                        }
                    }
                }
                crate::jsonrpc::JsonRpcMessage::Batch(requests) => {
                    let mut responses = Vec::new();
                    for request in requests {
                        let response = router.route(request).await;
                        if response.error.is_some() {
                            succeeded = false;
                        }
                        if response.id.is_some() {
                            responses.push(response);
                        }
                    }
                    if responses.is_empty() {
                        return match Response::builder()
                            .status(hyper::StatusCode::NO_CONTENT)
                            .body(Body::empty())
                        {
                            Ok(response) => response,
                            Err(_) => Response::new(Body::empty()),
                        };
                    }
                    match serde_json::to_value(responses) {
                        Ok(value) => Some(value),
                        Err(_) => {
                            succeeded = false;
                            None
                        }
                    }
                }
            },
            Err(error) => {
                succeeded = false;
                serde_json::to_value(crate::jsonrpc::JsonRpcResponse::error(
                    &error,
                    Some(serde_json::Value::Null),
                ))
                .ok()
            }
        };

        if succeeded {
            metrics.inc_successful_requests();
        } else {
            metrics.inc_failed_requests();
        }

        if let Some(payload) = response_payload {
            match to_http_response(&payload) {
                Ok(response) => response,
                Err(_) => error_response(
                    hyper::StatusCode::INTERNAL_SERVER_ERROR,
                    "failed to serialize response",
                ),
            }
        } else {
            match Response::builder()
                .status(hyper::StatusCode::NO_CONTENT)
                .body(Body::empty())
            {
                Ok(response) => response,
                Err(_) => Response::new(Body::empty()),
            }
        }
    }

    /// Start the RPC server and return a handle that can be used to stop it.
    pub async fn start(self) -> Result<RpcServerHandle> {
        let addr: SocketAddr = self.config.bind_address().parse::<SocketAddr>().map_err(
            |error: std::net::AddrParseError| RpcError::InternalError(error.to_string()),
        )?;

        let router = Arc::new(RpcRouter::new(self.context));
        let middleware = self.middleware.clone();
        let metrics = self.metrics.clone();
        let max_body_size = self.config.max_body_size;

        let make_service = make_service_fn(move |_| {
            let router = router.clone();
            let middleware = middleware.clone();
            let metrics = metrics.clone();
            async move {
                Ok::<_, Infallible>(service_fn(move |request| {
                    let router = router.clone();
                    let middleware = middleware.clone();
                    let metrics = metrics.clone();
                    async move {
                        let response = RpcServer::handle_request(
                            request,
                            router,
                            middleware,
                            metrics,
                            max_body_size,
                        )
                        .await;
                        Ok::<_, Infallible>(response)
                    }
                }))
            }
        });

        let incoming =
            AddrIncoming::bind(&addr).map_err(|error| RpcError::HttpError(error.to_string()))?;
        let listen_address = incoming.local_addr();
        let server = Server::builder(incoming).serve(make_service);
        let (shutdown_sender, shutdown_receiver) = oneshot::channel::<()>();
        let graceful = server.with_graceful_shutdown(async move {
            let _ = shutdown_receiver.await;
        });

        let join_handle = tokio::spawn(async move {
            graceful
                .await
                .map_err(|error: hyper::Error| RpcError::HttpError(error.to_string()))
        });

        Ok(RpcServerHandle {
            address: listen_address,
            shutdown: Some(shutdown_sender),
            join_handle,
        })
    }
}
