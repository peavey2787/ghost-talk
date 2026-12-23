use web_sys::{HtmlInputElement, HtmlTextAreaElement};
use yew::prelude::*;

use crate::model::{Profile, ProfilePatch};

#[derive(Properties, PartialEq)]
pub(super) struct P2pSettingsProps {
    pub profile: Profile,
    pub on_update: Callback<ProfilePatch>,
}

/// p2p-net infrastructure and this node's network policy. Relay service,
/// LAN discovery and IP rules need the app's native node; the web build
/// only reaches peers through relays.
#[component(P2pSettings)]
pub(super) fn p2p_settings(props: &P2pSettingsProps) -> Html {
    let error = use_state(String::new);
    let settings = &props.profile.settings;
    let native = crate::controllers::account::runs_native_node();
    html! {
        <div class="card form-grid p2p-settings-card"><h3>{"Direct transport (p2p-net)"}</h3>
          <p>{"With Auto, chat and live voice move to p2p-net after both sides exchange signed transport announcements (over Kaspa, or over the swarm in No-spend mode); Kaspa stays the fallback."}</p>
          { if native { node_policy(props, &error) } else { html! { <small>{"In a browser, Ghost Talk reaches peers only through p2p-net relays. The desktop and mobile apps run a full node that also connects directly."}</small> } } }
          <label>{"Relay peers (one multiaddr per line)"}<textarea class="p2p-relay-peers" value={settings.p2p_relay_peers.join("\n")} onchange={list_callback(props, &error, "p2pRelayPeers")} placeholder="/dns4/relay.example/tcp/443/wss/p2p/12D3KooW…" /></label>
          <label>{"Bootstrap peers (one multiaddr per line)"}<textarea class="p2p-bootstrap-peers" value={settings.p2p_bootstrap_peers.join("\n")} onchange={list_callback(props, &error, "p2pBootstrapPeers")} placeholder="p2p-net public bootstrap" /></label>
          <small>{"Leave both empty to use p2p-net's public bootstrap policy."}</small>
          { (!error.is_empty()).then(|| html! { <p class="warning p2p-settings-error">{(*error).clone()}</p> }) }
        </div>
    }
}

fn node_policy(props: &P2pSettingsProps, error: &UseStateHandle<String>) -> Html {
    let settings = &props.profile.settings;
    html! {
        <>
          <label class="toggle-row"><input type="checkbox" class="p2p-lan-discovery" checked={settings.p2p_lan_discovery} onchange={toggle_callback(props, "p2pLanDiscovery")}/><span><b>{"Find peers on my local network"}</b><small>{"Connects directly to Ghost Talk on the same network, with no relay."}</small></span></label>
          <label class="toggle-row"><input type="checkbox" class="p2p-relay-service" checked={settings.p2p_relay_service} onchange={toggle_callback(props, "p2pRelayService")}/><span><b>{"Act as a relay for other peers"}</b><small>{"Helps peers that cannot accept connections reach each other. Uses your bandwidth; relayed traffic stays end-to-end encrypted."}</small></span></label>
          <label>{"Blocked IP addresses (one address or CIDR range per line)"}<textarea class="p2p-blocked-ips" value={settings.p2p_blocked_ips.join("\n")} onchange={list_callback(props, error, "p2pBlockedIps")} placeholder="203.0.113.7\n198.51.100.0/24" /></label>
          <label>{"Accept incoming connections only from (one address or CIDR range per line)"}<textarea class="p2p-allowed-inbound-ips" value={settings.p2p_allowed_inbound_ips.join("\n")} onchange={list_callback(props, error, "p2pAllowedInboundIps")} placeholder="Empty accepts every address" /></label>
          <small>{"An incoming list also refuses relayed connections, whose address cannot be checked."}</small>
        </>
    }
}

fn toggle_callback(props: &P2pSettingsProps, field: &'static str) -> Callback<Event> {
    let profile = props.profile.clone();
    let on_update = props.on_update.clone();
    Callback::from(move |event: Event| {
        let checked = event.target_unchecked_into::<HtmlInputElement>().checked();
        if let Ok(patch) =
            crate::controllers::account::update_boolean_setting(&profile, field, checked)
        {
            on_update.emit(patch);
        }
    })
}

fn list_callback(
    props: &P2pSettingsProps,
    error: &UseStateHandle<String>,
    field: &'static str,
) -> Callback<Event> {
    let profile = props.profile.clone();
    let on_update = props.on_update.clone();
    let error = error.clone();
    Callback::from(move |event: Event| {
        let Some(area) = event.target_dyn_into::<HtmlTextAreaElement>() else {
            return;
        };
        match crate::controllers::account::update_setting(&profile, field, area.value()) {
            Ok(patch) => {
                error.set(String::new());
                on_update.emit(patch);
            }
            Err(message) => error.set(message),
        }
    })
}
