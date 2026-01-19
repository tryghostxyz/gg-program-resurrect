use crate::core::types::HeliusTx;
use eyre::eyre;
use itertools::Itertools;
use log::debug;
use reqwest::Client;
use serde::Serialize;
use solana_account::Account;
use solana_commitment_config::CommitmentConfig;
use solana_pubkey::Pubkey;
use solana_rpc_client::{
    api::response::transaction::Signature, nonblocking::rpc_client::RpcClient,
};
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

    pub async fn keep_fetching_txs_for_account(
        &self,
        address: &Pubkey,
    ) -> eyre::Result<Vec<HeliusTx>> {
        let mut all: Vec<HeliusTx> = Vec::new();
        let mut before = None;
        let mut page = 0;

        loop {
            let mut batch = fetch_helius_transactions_page(
                &self.http,
                &self.key,
                self.limiter.as_deref(),
                address,
                &before,
            )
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
            before = batch.last().and_then(|item| item.signature);
            all.append(&mut batch);
        }

        debug!("Finished fetching {} for {} ({} total txs)", page, address, all.len());
        Ok(all.into_iter().unique_by(|tx| tx.signature).collect())
    }

    pub async fn fetch_txs_for_account(
        &self,
        address: &Pubkey,
        before: &Option<Signature>,
    ) -> eyre::Result<Vec<HeliusTx>> {
        fetch_helius_transactions_page(
            &self.http,
            &self.key,
            self.limiter.as_deref(),
            address,
            before,
        )
        .await
    }
}

#[derive(Debug, Serialize)]
struct Params {
    sort_order: String,
    #[serde(rename = "api-key")]
    api_key: String,
    limit: usize,
    #[serde(rename = "before-signature", skip_serializing_if = "Option::is_none")]
    before_signature: Option<String>,
}

async fn fetch_helius_transactions_page(
    http: &Client,
    api_key: &str,
    limiter: Option<&DirectLimiter>,
    address: &Pubkey,
    before_signature: &Option<Signature>,
) -> eyre::Result<Vec<HeliusTx>> {
    if let Some(l) = limiter {
        l.until_ready().await;
    }

    let url = format!("{HELIUS_API_BASE}/addresses/{address}/transactions");
    let params = Params {
        sort_order: "desc".to_string(),
        api_key: api_key.to_string(),
        limit: 100,
        before_signature: before_signature.as_ref().map(|s| s.to_string()),
    };

    let resp = http.get(&url).query(&params).send().await?;

    let status = resp.status();
    if !status.is_success() {
        return Err(eyre!("Helius API error {}", status));
    }

    Ok(resp.json::<Vec<HeliusTx>>().await?)
}
