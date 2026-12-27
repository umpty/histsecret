//! Secrets with a form of their own, that are known wherever they stand.
//!
//! The forms come from the rules of gitleaks 8.30.1, which has the MIT license.
//! The notice is in `docs/licenses/gitleaks.txt`.

use std::ops::Range;
use std::sync::OnceLock;

use aho_corasick::AhoCorasick;
use regex::bytes::Regex;

use super::{Found, Kind, pattern, value};

pub(super) struct Token {
    kind: Kind,
    /// Text that has to be there, in small letters, before the pattern is tried.
    start: &'static str,
    pattern: &'static str,
    regex: OnceLock<Regex>,
}

const fn token(
    id: &'static str,
    title: &'static str,
    start: &'static str,
    pattern: &'static str,
    replace: &'static str,
) -> Token {
    Token {
        kind: Kind { id, title, replace },
        start,
        pattern,
        regex: OnceLock::new(),
    }
}

const GITHUB: &str = "https://github.com/settings/tokens";
const GITLAB: &str = "https://gitlab.com/-/user_settings/personal_access_tokens";
const GITLAB_PROJECT: &str = "the settings of the GitLab project it belongs to";
const SLACK: &str = "https://api.slack.com/apps";
const DIGITALOCEAN: &str = "https://cloud.digitalocean.com/account/api/tokens";
const SHOPIFY: &str = "the settings of the app in the Shopify admin";
const PLANETSCALE: &str = "https://app.planetscale.com";
const GRAFANA: &str = "the service accounts of the Grafana server";
const DISCORD: &str = "https://discord.com/developers/applications";
const VAULT: &str = "the Vault server, by revoking the token";

pub(super) static TOKENS: [Token; 104] = [
    token(
        "private-key",
        "Private key",
        "-----begin",
        r"-----BEGIN[ A-Z0-9_-]{0,100}PRIVATE KEY(?: BLOCK)?-----(?:\\+[nr]|[\s\x22'])*(?:[A-Za-z-]{4,20}: |[A-Za-z0-9+/=]{16,})[\s\S]*?(?:-----END[ A-Z0-9_-]{0,100}-----|\z)",
        "a new key pair, and take the old public key out wherever it is allowed",
    ),
    token(
        "github-token",
        "GitHub token",
        "gh",
        r"\bgh[pousr]_[0-9A-Za-z]{36,}",
        GITHUB,
    ),
    token(
        "github-token",
        "GitHub token",
        "github_pat_",
        r"github_pat_\w{60,}",
        GITHUB,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glpat-",
        r"glpat-[\w-]{20,}",
        GITLAB,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "gldt-",
        r"gldt-[\w-]{20,}",
        GITLAB_PROJECT,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glrt-",
        r"glrt-[\w-]{20,}",
        GITLAB_PROJECT,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glcbt-",
        r"glcbt-[0-9a-zA-Z]{1,5}_[\w-]{20,}",
        GITLAB_PROJECT,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glptt-",
        r"glptt-[0-9a-f]{40}",
        GITLAB_PROJECT,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glft-",
        r"glft-[\w-]{20,}",
        GITLAB,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glimt-",
        r"glimt-[\w-]{25,}",
        GITLAB,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glsoat-",
        r"glsoat-[\w-]{20,}",
        GITLAB,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glffct-",
        r"glffct-[\w-]{20,}",
        GITLAB_PROJECT,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "glagent-",
        r"glagent-[\w-]{50,}",
        GITLAB_PROJECT,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "gloas-",
        r"gloas-[\w-]{64,}",
        GITLAB,
    ),
    token(
        "gitlab-token",
        "GitLab token",
        "gr1348941",
        r"GR1348941[\w-]{20,}",
        GITLAB_PROJECT,
    ),
    token(
        "aws-key",
        "AWS bedrock key",
        "absk",
        r"\bABSK[A-Za-z0-9+/]{109,269}={0,2}",
        "https://console.aws.amazon.com/iam",
    ),
    token(
        "anthropic-key",
        "Anthropic key",
        "sk-ant-",
        r"sk-ant-[a-z0-9]+-[\w-]{20,}",
        "https://console.anthropic.com/settings/keys",
    ),
    token(
        "openai-key",
        "OpenAI key",
        "sk-",
        r"\bsk-(?:(?:proj|svcacct|admin)-[\w-]{40,}|[a-zA-Z0-9]{20}T3BlbkFJ[a-zA-Z0-9]{20})",
        "https://platform.openai.com/api-keys",
    ),
    token(
        "openrouter-key",
        "OpenRouter key",
        "sk-or-",
        r"\bsk-or-v1-[0-9a-f]{64}",
        "https://openrouter.ai/settings/keys",
    ),
    token(
        "groq-key",
        "Groq key",
        "gsk_",
        r"\bgsk_[a-zA-Z0-9]{52}",
        "https://console.groq.com/keys",
    ),
    token(
        "huggingface-token",
        "Hugging Face token",
        "hf_",
        r"\bhf_[a-zA-Z]{34}",
        "https://huggingface.co/settings/tokens",
    ),
    token(
        "huggingface-token",
        "Hugging Face token",
        "api_org_",
        r"\bapi_org_[a-zA-Z]{34}",
        "https://huggingface.co/settings/tokens",
    ),
    token(
        "perplexity-key",
        "Perplexity key",
        "pplx-",
        r"\bpplx-[a-zA-Z0-9]{48}",
        "https://www.perplexity.ai/settings/api",
    ),
    token(
        "google-key",
        "Google API key",
        "aiza",
        r"\bAIza[\w-]{35}",
        "https://console.cloud.google.com/apis/credentials",
    ),
    token(
        "google-oauth",
        "Google OAuth secret",
        "gocspx-",
        r"\bGOCSPX-[\w-]{28}",
        "https://console.cloud.google.com/apis/credentials",
    ),
    token(
        "google-oauth",
        "Google access token",
        "ya29.",
        r"\bya29\.[\w-]{30,}",
        "https://myaccount.google.com/connections",
    ),
    token(
        "slack-token",
        "Slack token",
        "xox",
        r"\bxox[abeoprs](?:\.xox[bp])?-[0-9A-Za-z-]{16,}",
        SLACK,
    ),
    token(
        "slack-token",
        "Slack token",
        "xapp-",
        r"\bxapp-\d-[A-Z0-9]+-\d+-[a-z0-9]+",
        SLACK,
    ),
    token(
        "slack-webhook",
        "Slack webhook",
        "hooks.slack.com",
        r"hooks\.slack\.com/(?:services|workflows|triggers)/[A-Za-z0-9+/]{40,}",
        SLACK,
    ),
    token(
        "teams-webhook",
        "Teams webhook",
        "webhook.office.com",
        r"[a-z0-9]+\.webhook\.office\.com/webhookb2/[\w@/-]{60,}",
        "the connectors of the Teams channel",
    ),
    token(
        "discord-webhook",
        "Discord webhook",
        "/api/webhooks/",
        r"discord(?:app)?\.com/api/webhooks/\d{17,20}/[\w-]{60,}",
        "the integrations of the Discord channel",
    ),
    token(
        "discord-token",
        "Discord bot token",
        ".",
        r"\b[MNO][A-Za-z\d_-]{23,27}\.[\w-]{6}\.[\w-]{27,}",
        DISCORD,
    ),
    token(
        "telegram-token",
        "Telegram bot token",
        ":a",
        r"\d{8,10}:A[\w-]{34}",
        "@BotFather in Telegram, with /revoke",
    ),
    token(
        "stripe-key",
        "Stripe key",
        "k_",
        r"\b[sr]k_(?:test|live|prod)_[a-zA-Z0-9]{10,}",
        "https://dashboard.stripe.com/apikeys",
    ),
    token(
        "stripe-key",
        "Stripe webhook secret",
        "whsec_",
        r"\bwhsec_[a-zA-Z0-9+/]{32,}",
        "https://dashboard.stripe.com/webhooks",
    ),
    token(
        "square-token",
        "Square token",
        "sq0",
        r"\bsq0(?:atp|csp)-[\w-]{22,}",
        "https://developer.squareup.com/apps",
    ),
    token(
        "shopify-token",
        "Shopify token",
        "shp",
        r"\bshp(?:at|ca|pa|ss)_[a-fA-F0-9]{32}",
        SHOPIFY,
    ),
    token(
        "npm-token",
        "npm token",
        "npm_",
        r"\bnpm_[A-Za-z0-9]{36}",
        "https://www.npmjs.com/settings/~/tokens",
    ),
    token(
        "pypi-token",
        "PyPI token",
        "pypi-",
        r"\bpypi-Ag[EN][\w-]{50,}",
        "https://pypi.org/manage/account/token/",
    ),
    token(
        "rubygems-key",
        "RubyGems key",
        "rubygems_",
        r"\brubygems_[a-f0-9]{48}",
        "https://rubygems.org/profile/api_keys",
    ),
    token(
        "crates-token",
        "crates.io token",
        "cio",
        r"\bcio[a-zA-Z0-9]{32}\b",
        "https://crates.io/settings/tokens",
    ),
    token(
        "clojars-token",
        "Clojars token",
        "clojars_",
        r"(?i)CLOJARS_[a-z0-9]{60}",
        "https://clojars.org/tokens",
    ),
    token(
        "docker-token",
        "Docker Hub token",
        "dckr_",
        r"\bdckr_(?:pat|oat)_[\w-]{27,}",
        "https://app.docker.com/settings/personal-access-tokens",
    ),
    token(
        "artifactory-key",
        "Artifactory key",
        "akcp",
        r"\bAKCp[A-Za-z0-9]{69}",
        "the profile page of the Artifactory server",
    ),
    token(
        "artifactory-key",
        "Artifactory token",
        "cmvmd",
        r"\bcmVmd[A-Za-z0-9]{59}",
        "the profile page of the Artifactory server",
    ),
    token(
        "digitalocean-token",
        "DigitalOcean token",
        "do",
        r"\bdo[opr]_v1_[a-f0-9]{64}",
        DIGITALOCEAN,
    ),
    token(
        "flyio-token",
        "Fly.io token",
        "fo1_",
        r"\bfo1_[\w-]{43}",
        "https://fly.io/tokens",
    ),
    token(
        "flyio-token",
        "Fly.io token",
        "fm",
        r"\bfm[12][ar]?_[a-zA-Z0-9+/]{100,}={0,3}",
        "https://fly.io/tokens",
    ),
    token(
        "heroku-key",
        "Heroku key",
        "hrku-",
        r"\bHRKU-[\w-]{36,}",
        "https://dashboard.heroku.com/account",
    ),
    token(
        "netlify-token",
        "Netlify token",
        "nfp_",
        r"\bnfp_[a-zA-Z0-9]{36,}",
        "https://app.netlify.com/user/applications",
    ),
    token(
        "vercel-token",
        "Vercel token",
        "vc",
        r"\bvc[pikar]_[a-zA-Z0-9]{24,}",
        "https://vercel.com/account/settings/tokens",
    ),
    token(
        "cloudflare-key",
        "Cloudflare origin key",
        "v1.0-",
        r"\bv1\.0-[a-f0-9]{24}-[a-f0-9]{146}",
        "https://dash.cloudflare.com/profile/api-tokens",
    ),
    token(
        "cloudflare-key",
        "Cloudflare token",
        "cf",
        r"\bcf(?:ut|at|k)_[a-zA-Z0-9]{40,}",
        "https://dash.cloudflare.com/profile/api-tokens",
    ),
    token(
        "supabase-key",
        "Supabase key",
        "sb",
        r"\bsb(?:p_[a-f0-9]{40}|_secret_[\w-]{20,})",
        "https://supabase.com/dashboard/account/tokens",
    ),
    token(
        "scalingo-token",
        "Scalingo token",
        "tk-us-",
        r"\btk-us-[\w-]{48}",
        "https://dashboard.scalingo.com/account/tokens",
    ),
    token(
        "tailscale-key",
        "Tailscale key",
        "tskey-",
        r"\btskey-[a-z]+-[\w-]{20,}",
        "https://login.tailscale.com/admin/settings/keys",
    ),
    token(
        "azure-secret",
        "Azure client secret",
        "q~",
        r"[a-zA-Z0-9_~.]{3}\dQ~[a-zA-Z0-9_~.-]{31,34}",
        "https://entra.microsoft.com",
    ),
    token(
        "databricks-token",
        "Databricks token",
        "dapi",
        r"\bdapi[a-f0-9]{32}(?:-\d)?",
        "the developer settings of the Databricks workspace",
    ),
    token(
        "clickhouse-key",
        "ClickHouse Cloud key",
        "4b1d",
        r"\b4b1d[A-Za-z0-9]{38}\b",
        "https://console.clickhouse.cloud",
    ),
    token(
        "planetscale-token",
        "PlanetScale token",
        "pscale_",
        r"\bpscale_(?:tkn|oauth|pw)_[\w=.-]{32,}",
        PLANETSCALE,
    ),
    token(
        "vault-token",
        "Vault token",
        "hv",
        r"\bhv[sbr]\.[\w-]{24,}",
        VAULT,
    ),
    token(
        "terraform-token",
        "Terraform token",
        ".atlasv1.",
        r"(?i)\b[a-z0-9]{14}\.atlasv1\.[a-z0-9_=-]{60,}",
        "https://app.terraform.io/app/settings/tokens",
    ),
    token(
        "pulumi-token",
        "Pulumi token",
        "pul-",
        r"\bpul-[a-f0-9]{40}",
        "https://app.pulumi.com/account/tokens",
    ),
    token(
        "doppler-token",
        "Doppler token",
        "dp.",
        r"\bdp\.(?:pt|st|ct|sa|scim|audit)\.[a-zA-Z0-9.]{40,}",
        "https://dashboard.doppler.com/workplace",
    ),
    token(
        "infracost-key",
        "Infracost key",
        "ico-",
        r"\bico-[a-zA-Z0-9]{32}\b",
        "https://dashboard.infracost.io",
    ),
    token(
        "prefect-key",
        "Prefect key",
        "pnu_",
        r"\bpnu_[a-zA-Z0-9]{36}",
        "https://app.prefect.cloud",
    ),
    token(
        "harness-key",
        "Harness key",
        "at.",
        r"\b(?:pat|sat)\.[\w-]{22}\.[a-zA-Z0-9]{24}\.[a-zA-Z0-9]{20}",
        "https://app.harness.io",
    ),
    token(
        "octopus-key",
        "Octopus Deploy key",
        "api-",
        r"\bAPI-[A-Z0-9]{26,}\b",
        "the profile page of the Octopus server",
    ),
    token(
        "postman-key",
        "Postman key",
        "pmak-",
        r"\bPMAK-[a-f0-9]{24}-[a-f0-9]{34}",
        "https://web.postman.co/settings/me/api-keys",
    ),
    token(
        "grafana-token",
        "Grafana token",
        "glsa_",
        r"\bglsa_[A-Za-z0-9]{32}_[A-Fa-f0-9]{8}",
        GRAFANA,
    ),
    token(
        "grafana-token",
        "Grafana Cloud token",
        "glc_",
        r"\bglc_[A-Za-z0-9+/]{32,}={0,3}",
        "https://grafana.com/profile/api-keys",
    ),
    token(
        "grafana-token",
        "Grafana key",
        "eyjrijoi",
        r"\beyJrIjoi[A-Za-z0-9]{70,}={0,3}",
        GRAFANA,
    ),
    token(
        "sentry-token",
        "Sentry token",
        "sntry",
        r"\bsntry[su]_[A-Za-z0-9+/=_]{60,}",
        "https://sentry.io/settings/account/api/auth-tokens/",
    ),
    token(
        "newrelic-key",
        "New Relic key",
        "nrak-",
        r"\bNRAK-[A-Z0-9]{27}",
        "https://one.newrelic.com/api-keys",
    ),
    token(
        "dynatrace-token",
        "Dynatrace token",
        "dt0",
        r"\bdt0[a-z]\d\d\.[A-Z0-9a-z]{8,24}\.[A-Z0-9a-z]{64}",
        "the access tokens page of the Dynatrace environment",
    ),
    token(
        "sendgrid-key",
        "SendGrid key",
        "sg.",
        r"\bSG\.[\w-]{16,32}\.[\w-]{32,64}",
        "https://app.sendgrid.com/settings/api_keys",
    ),
    token(
        "brevo-key",
        "Brevo key",
        "xkeysib-",
        r"\bxkeysib-[a-f0-9]{64}-[a-zA-Z0-9]{16}",
        "https://app.brevo.com/settings/keys/api",
    ),
    token(
        "mailgun-key",
        "Mailgun key",
        "key-",
        r"\bkey-[a-f0-9]{32}\b",
        "https://app.mailgun.com/settings/api_security",
    ),
    token(
        "mailchimp-key",
        "Mailchimp key",
        "-us",
        r"\b[a-f0-9]{32}-us\d{1,2}\b",
        "https://admin.mailchimp.com/account/api/",
    ),
    token(
        "twilio-key",
        "Twilio key",
        "sk",
        r"\bSK[0-9a-f]{32}\b",
        "https://console.twilio.com",
    ),
    token(
        "notion-token",
        "Notion token",
        "ntn_",
        r"\bntn_[0-9]{11}[A-Za-z0-9]{35}",
        "https://www.notion.so/profile/integrations",
    ),
    token(
        "linear-key",
        "Linear key",
        "lin_",
        r"\blin_(?:api|oauth)_[a-zA-Z0-9]{40}",
        "https://linear.app/settings/account/security",
    ),
    token(
        "airtable-token",
        "Airtable token",
        "pat",
        r"\bpat[a-zA-Z0-9]{14}\.[a-f0-9]{64}",
        "https://airtable.com/create/tokens",
    ),
    token(
        "figma-token",
        "Figma token",
        "figd_",
        r"\bfigd_[\w-]{40,}",
        "https://www.figma.com/settings",
    ),
    token(
        "atlassian-token",
        "Atlassian token",
        "atatt3",
        r"\bATATT3[\w=-]{100,}",
        "https://id.atlassian.com/manage-profile/security/api-tokens",
    ),
    token(
        "bitbucket-token",
        "Bitbucket token",
        "atbb",
        r"\bATBB[a-zA-Z0-9]{24,}",
        "https://id.atlassian.com/manage-profile/security/api-tokens",
    ),
    token(
        "sourcegraph-token",
        "Sourcegraph token",
        "sgp_",
        r"\bsgp_(?:(?:[a-fA-F0-9]{16}|local)_)?[a-fA-F0-9]{40}",
        "https://sourcegraph.com/user/settings/tokens",
    ),
    token(
        "1password-token",
        "1Password secret key",
        "a3-",
        r"\bA3-[A-Z0-9]{6}-(?:[A-Z0-9]{11}|[A-Z0-9]{6}-[A-Z0-9]{5})-[A-Z0-9]{5}-[A-Z0-9]{5}-[A-Z0-9]{5}\b",
        "https://my.1password.com/profile",
    ),
    token(
        "1password-token",
        "1Password service token",
        "ops_eyj",
        r"\bops_eyJ[a-zA-Z0-9+/_-]{100,}={0,3}",
        "https://my.1password.com/developer-tools",
    ),
    token(
        "age-key",
        "age secret key",
        "age-secret-key-1",
        r"AGE-SECRET-KEY-1[A-Za-z0-9]{58}",
        "a new key, and encrypt the files again",
    ),
    token(
        "openshift-token",
        "OpenShift token",
        "sha256~",
        r"\bsha256~[\w-]{43}",
        "the OpenShift server, by logging that session out",
    ),
    token(
        "easypost-key",
        "EasyPost key",
        "ez",
        r"\bEZ[AT]K[a-zA-Z0-9]{54}\b",
        "https://app.easypost.com/account/api-keys",
    ),
    token(
        "shippo-token",
        "Shippo token",
        "shippo_",
        r"\bshippo_(?:live|test)_[a-fA-F0-9]{40}",
        "https://portal.goshippo.com/api-config/api",
    ),
    token(
        "duffel-token",
        "Duffel token",
        "duffel_",
        r"\bduffel_(?:test|live)_[\w=-]{43}",
        "https://app.duffel.com",
    ),
    token(
        "frameio-token",
        "Frame.io token",
        "fio-u-",
        r"\bfio-u-[\w=-]{64}",
        "https://developer.frame.io",
    ),
    token(
        "maxmind-key",
        "MaxMind key",
        "_mmk",
        r"\b[A-Za-z0-9]{6}_[A-Za-z0-9]{29}_mmk\b",
        "https://www.maxmind.com/en/accounts/current/license-key",
    ),
    token(
        "adobe-secret",
        "Adobe client secret",
        "p8e-",
        r"\bp8e-[a-zA-Z0-9]{32}\b",
        "https://developer.adobe.com/console",
    ),
    token(
        "readme-key",
        "ReadMe key",
        "rdme_",
        r"\brdme_[a-z0-9]{70}",
        "https://dash.readme.com",
    ),
    token(
        "facebook-token",
        "Facebook token",
        "eaa",
        r"\bEAA[MC][a-zA-Z0-9]{100,}",
        "https://developers.facebook.com/apps",
    ),
    token(
        "flutterwave-key",
        "Flutterwave key",
        "flwseck",
        r"\bFLWSECK(?:_TEST)?-[a-hA-H0-9]{12,32}(?:-X)?",
        "https://app.flutterwave.com/dashboard/settings/apis/live",
    ),
    token(
        "alibaba-key",
        "Alibaba key id",
        "ltai",
        r"\bLTAI[a-zA-Z0-9]{20}\b",
        "https://ram.console.aliyun.com/manage/ak",
    ),
    token(
        "authress-key",
        "Authress key",
        ".acc",
        r"\b(?:sc|ext|scauth|authress)_[a-zA-Z0-9]{5,30}\.[a-zA-Z0-9]{4,6}\.acc[_-][a-zA-Z0-9-]{10,32}\.[a-zA-Z0-9+/_=-]{30,120}",
        "https://authress.io/app",
    ),
    token(
        "settlemint-token",
        "SettleMint token",
        "sm_",
        r"\bsm_(?:aat|pat|sat)_[a-zA-Z0-9]{16}\b",
        "https://console.settlemint.com",
    ),
    token(
        "jwt",
        "JSON web token",
        "eyj",
        r"\beyJ[\w-]{10,}\.eyJ[\w-]{10,}\.[\w-]{10,}",
        "the service that issued it, and end its session",
    ),
];

/// Names of keys, which are of no use without the secret that belongs to them.
static KEY_IDS: [Token; 1] = [token(
    "aws-key-id",
    "AWS key id",
    "a",
    r"\b(?:A3T[A-Z0-9]|AKIA|ASIA|ABIA|ACCA)[A-Z2-7]{16}\b",
    "https://console.aws.amazon.com/iam",
)];

/// Finds which tokens can be in a text at all, in one pass.
struct Starts {
    automaton: AhoCorasick,
    /// The numbers of the tokens that need each start.
    tokens: Vec<Vec<usize>>,
}

fn starts() -> &'static Starts {
    static STARTS: OnceLock<Starts> = OnceLock::new();
    STARTS.get_or_init(|| {
        let mut starts: Vec<&str> = Vec::new();
        let mut tokens: Vec<Vec<usize>> = Vec::new();
        for (number, token) in all().enumerate() {
            let known = starts.iter().position(|start| *start == token.start);
            let at = known.unwrap_or(starts.len());
            if known.is_none() {
                starts.push(token.start);
                tokens.push(Vec::new());
            }
            tokens[at].push(number);
        }
        let automaton = AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(starts)
            .expect("a test builds the automaton from these constants");
        Starts { automaton, tokens }
    })
}

fn all() -> impl Iterator<Item = &'static Token> {
    TOKENS.iter().chain(&KEY_IDS)
}

pub(super) fn find(text: &[u8], found: &mut Vec<Found>) {
    let starts = starts();
    let mut possible: Vec<usize> = starts
        .automaton
        .find_overlapping_iter(text)
        .flat_map(|start| &starts.tokens[start.pattern().as_usize()])
        .copied()
        .collect();
    possible.sort_unstable();
    possible.dedup();
    for number in possible {
        let (token, is_certain) = match number.checked_sub(TOKENS.len()) {
            None => (&TOKENS[number], true),
            Some(number) => (&KEY_IDS[number], false),
        };
        for place in token.places(text) {
            found.push(Found {
                place,
                kind: token.kind,
                is_certain,
            });
        }
    }
}

impl Token {
    fn places(&self, text: &[u8]) -> Vec<Range<usize>> {
        self.regex
            .get_or_init(|| pattern(self.pattern))
            .find_iter(text)
            .filter(|part| value::is_varied(part.as_bytes()) && !is_example(part.as_bytes()))
            .map(|part| part.start()..run_end(text, part.end()))
            .collect()
    }
}

/// Whether the token is one of a manual.
fn is_example(token: &[u8]) -> bool {
    let lower = token.to_ascii_lowercase();
    [
        &b"example"[..],
        b"xxxx",
        b"1234567890abcdef",
        b"abcdefghij",
        b"your",
    ]
    .iter()
    .any(|part| crate::format::find(&lower, part).is_some())
}

/// Takes in the rest of a word, so that a token that is longer than expected
/// does not stick out.
fn run_end(text: &[u8], end: usize) -> usize {
    end + text[end..]
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric() || b"_-+/=".contains(byte))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_is_valid_and_can_be_reached() {
        for token in all() {
            assert!(
                pattern(token.pattern).find(b"").is_none(),
                "{}",
                token.kind.id
            );
            assert_eq!(token.start, token.start.to_ascii_lowercase());
        }
    }

    /// Text of the form of every pattern is found as a whole, also in the middle
    /// of an address and when it is longer than usual.
    #[test]
    fn finds_every_kind_of_token() {
        use proptest::strategy::{Strategy, ValueTree};
        use proptest::test_runner::TestRunner;

        let mut runner = TestRunner::deterministic();
        let mut missed = Vec::new();
        for token in all() {
            let form = token
                .pattern
                .replace(r"\b", "")
                .replace("(?i)", "")
                .replace(r"|\z", "")
                .replace(r"[\s\S]", "[a-zA-Z0-9\n]");
            let form = form
                .replace(r"\w", "[A-Za-z0-9_]")
                .replace("[[A-Za-z0-9_]", "[A-Za-z0-9_")
                .replace(r"\d", "[0-9]");
            let strategy = proptest::string::string_regex(&form).unwrap();
            let longer = if token.pattern.ends_with(r"\b") {
                ""
            } else {
                "0"
            };
            let mut tried = 0;
            for _ in 0..200 {
                let sample = strategy.new_tree(&mut runner).unwrap().current();
                if !sample.is_ascii()
                    || !value::is_varied(sample.as_bytes())
                    || is_example(sample.as_bytes())
                {
                    continue;
                }
                tried += 1;
                let text = format!("fetch 'https://x.io/{sample}{longer}' now");
                let mut found = Vec::new();
                find(text.as_bytes(), &mut found);
                let is_whole = found.iter().any(|found| {
                    found.kind == token.kind
                        && found.place.start <= 20
                        && found.place.end >= 20 + sample.len() + longer.len()
                });
                if !is_whole {
                    missed.push((token.kind.id, text));
                    break;
                }
            }
            assert!(tried > 0, "{}", token.kind.id);
        }
        assert!(missed.is_empty(), "{missed:#?}");
    }
}
