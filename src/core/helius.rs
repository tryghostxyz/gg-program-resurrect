//! Helius API client for fetching transactions and accounts.

use crate::core::types::{HeliusTransaction, ParsedTransaction, TransactionProvider};
use eyre::eyre;
use itertools::Itertools;
use log::debug;
use reqwest::Client;
use serde::Serialize;
use solana_account::Account;
use solana_commitment_config::CommitmentConfig;
use solana_pubkey::Pubkey;
use solana_rpc_client::nonblocking::rpc_client::RpcClient;
use std::{env, num::NonZeroU32, sync::Arc};

use governor::{
    Quota, RateLimiter,
    clock::DefaultClock,
    state::{InMemoryState, direct::NotKeyed},
};

const HELIUS_RPC_BASE: &str = "https://mainnet.helius-rpc.com";
const HELIUS_API_BASE: &str = "https://api-mainnet.helius-rpc.com/v0";

type DirectLimiter = RateLimiter<NotKeyed, InMemoryState, DefaultClock>;

pub struct Helius {
    key: Arc<String>,
    rpc: RpcClient,
    http: Client,
    limiter: Option<Arc<DirectLimiter>>,
}

impl Helius {
    pub fn new(max_rps: u32) -> eyre::Result<Self> {
        let api_key = env::var("HELIUS_API_KEY")?;
        let rpc_url = format!("{HELIUS_RPC_BASE}/?api-key={api_key}");

        let rpc = RpcClient::new_with_commitment(rpc_url, CommitmentConfig::finalized());
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;

        let q =
            Quota::per_second(NonZeroU32::new(max_rps).ok_or_else(|| eyre!("invalid max_rps"))?);
        let limiter = Some(Arc::new(RateLimiter::direct(q)));

        Ok(Self { key: Arc::new(api_key), rpc, http, limiter })
    }

    #[inline]
    async fn throttle(&self) {
        if let Some(l) = &self.limiter {
            l.until_ready().await;
        }
    }

    pub async fn fetch_account(&self, pubkey: &Pubkey) -> eyre::Result<Account> {
        self.throttle().await;
        Ok(self.rpc.get_account(pubkey).await?)
    }

    /// Fetches all transactions for an account, handling pagination internally.
    pub async fn keep_fetching_txs_for_account(
        &self,
        address: &Pubkey,
    ) -> eyre::Result<Vec<ParsedTransaction>> {
        let mut all: Vec<ParsedTransaction> = Vec::new();
        let mut before_signature: Option<String> = None;
        let mut page = 0;

        loop {
            let batch = self
                .fetch_transactions_page(address, before_signature.as_deref())
                .await?;

            if batch.is_empty() {
                break;
            }

            page += 1;
            debug!(
                "Fetched page {} for {} ({} txs, total {})",
                page,
                address,
                batch.len(),
                all.len() + batch.len()
            );

            // Get the last signature for pagination
            before_signature = batch.last().and_then(|tx| tx.signature.map(|s| s.to_string()));

            all.extend(batch);
        }

        debug!("Finished fetching {} pages for {} ({} total txs)", page, address, all.len());
        Ok(all.into_iter().unique_by(|tx| tx.signature).collect())
    }

    /// Fetches a single page of transactions using the REST API.
    async fn fetch_transactions_page(
        &self,
        address: &Pubkey,
        before_signature: Option<&str>,
    ) -> eyre::Result<Vec<ParsedTransaction>> {
        self.throttle().await;

        let url = format!("{HELIUS_API_BASE}/addresses/{address}/transactions");
        let params = RestParams {
            sort_order: "desc".to_string(),
            api_key: self.key.to_string(),
            limit: 100,
            before_signature: before_signature.map(|s| s.to_string()),
        };

        let resp = self.http.get(&url).query(&params).send().await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(eyre!("Helius API error {}: {}", status, body));
        }

        let body = resp.text().await?;
        debug!("Helius REST response length: {} bytes", body.len());

        let helius_txs: Vec<HeliusTransaction> = serde_json::from_str(&body).map_err(|e| {
            debug!("Failed to parse response: {}", &body[..body.len().min(500)]);
            eyre!("Failed to parse Helius response: {}", e)
        })?;

        // Convert to generic ParsedTransaction format
        let txs = helius_txs
            .into_iter()
            .filter_map(|tx| tx.into_parsed())
            .collect();

        Ok(txs)
    }
}

/// Implement the TransactionProvider trait for Helius
impl TransactionProvider for Helius {
    async fn fetch_transactions(&self, address: &Pubkey) -> eyre::Result<Vec<ParsedTransaction>> {
        self.keep_fetching_txs_for_account(address).await
    }
}

#[derive(Debug, Serialize)]
struct RestParams {
    sort_order: String,
    #[serde(rename = "api-key")]
    api_key: String,
    limit: usize,
    #[serde(rename = "before-signature", skip_serializing_if = "Option::is_none")]
    before_signature: Option<String>,
}
