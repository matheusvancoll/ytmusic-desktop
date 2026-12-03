//! Cliente minimo da API interna do YouTube Music (InnerTube, a mesma que o
//! site usa). Nao e uma API oficial: o formato das respostas pode mudar, por
//! isso o parser procura os blocos pelo nome em vez de seguir caminhos fixos.

use crate::auth::{Auth, ORIGIN};
use crate::util;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub video_id: String,
    pub title: String,
    pub artists: String,
    pub album: String,
    pub duration_secs: u32,
    pub thumb: String,
}

#[derive(Clone, Debug, Default)]
pub struct Playlist {
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub thumb: String,
}

/// Quem enxerga uma playlist criada na conta.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Privacy {
    #[default]
    Private,
    Unlisted,
    Public,
}

impl Privacy {
    fn api(self) -> &'static str {
        match self {
            Privacy::Private => "PRIVATE",
            Privacy::Unlisted => "UNLISTED",
            Privacy::Public => "PUBLIC",
        }
    }
}

/// Item de uma prateleira da pagina inicial.
#[derive(Clone, Debug)]
pub enum HomeItem {
    Song(Track),
    /// Playlist, album ou mix (qualquer coisa que abre com `browse`).
    Playlist(Playlist),
}

/// Prateleira horizontal da pagina inicial ("Ouvir de novo", "Mixes"...).
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    /// Linha pequena acima do titulo (o nome da conta, na home logada). Pode ser vazia.
    pub strapline: String,
    pub title: String,
    pub items: Vec<HomeItem>,
}

/// Temas usados para sortear as sugestoes de quem ainda nao conectou a conta.
const DISCOVER_SEEDS: [&str; 24] = [
    "Pop hits",
    "Sertanejo",
    "Funk brasileiro",
    "MPB clássicos",
    "Rock nacional",
    "Pagode",
    "Lofi hip hop",
    "Música eletrônica",
    "Hip hop",
    "Reggae",
    "Jazz",
    "Bossa nova",
    "Rock clássico",
    "Indie",
    "K-pop",
    "Músicas para treinar",
    "Músicas para relaxar",
    "Músicas para estudar",
    "Anos 80",
    "Anos 90",
    "Músicas românticas",
    "Forró",
    "Samba",
    "Músicas para dirigir",
];

#[derive(Clone)]
pub struct Client {
    auth: Option<Auth>,
    agent: ureq::Agent,
}

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36";
const SONGS_FILTER: &str = "EgWKAQIIAWoMEA4QChADEAQQCRAF";

impl Client {
    pub fn new(auth: Option<Auth>) -> Client {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        Client {
            auth,
            agent: config.into(),
        }
    }

    pub fn is_logged_in(&self) -> bool {
        self.auth.is_some()
    }

    fn post(&self, endpoint: &str, mut body: Value) -> Result<Value, String> {
        body["context"] = json!({
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": format!("1.{}.01.00", util::today_yyyymmdd()),
                "hl": "pt",
            },
            "user": {},
        });
        let url = format!("{ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false");
        let mut req = self
            .agent
            .post(&url)
            .header("User-Agent", UA)
            .header("Origin", ORIGIN)
            .header("X-Goog-AuthUser", "0")
            .header("Accept-Language", "pt-BR,pt;q=0.9,en;q=0.8");
        if let Some(auth) = &self.auth {
            req = req
                .header("Cookie", &auth.cookie_header())
                .header("Authorization", &auth.authorization());
        } else {
            req = req.header("Cookie", "SOCS=CAI");
        }
        let mut resp = req.send_json(&body).map_err(|e| friendly(&e))?;
        resp.body_mut().read_json::<Value>().map_err(|e| e.to_string())
    }

    pub fn search(&self, query: &str) -> Result<Vec<Track>, String> {
        let resp = self.post("search", json!({ "query": query, "params": SONGS_FILTER }))?;
        Ok(parse_tracks(&resp))
    }

    /// Musicas curtidas ("Liked songs"). Exige conta conectada.
    pub fn liked(&self) -> Result<Vec<Track>, String> {
        self.browse_tracks("VLLM")
    }

    pub fn playlist(&self, browse_id: &str) -> Result<Vec<Track>, String> {
        self.browse_tracks(browse_id)
    }

    fn browse_tracks(&self, browse_id: &str) -> Result<Vec<Track>, String> {
        let mut resp = self.post("browse", json!({ "browseId": browse_id }))?;
        // Paginas de album nao repetem artista e album em cada linha: vem do cabecalho.
        let album = if browse_id.starts_with("MPRE") { album_header(&resp) } else { None };
        let parse = |page: &Value| match &album {
            Some(album) => parse_album_tracks(page, album),
            None => parse_tracks(page),
        };
        let mut tracks = parse(&resp);
        // Listas grandes vem em paginas; segue o token de continuacao.
        for _ in 0..20 {
            let Some(token) = continuation_token(&resp) else { break };
            match self.post("browse", json!({ "continuation": token })) {
                Ok(next) => {
                    let more = parse(&next);
                    if more.is_empty() {
                        break;
                    }
                    tracks.extend(more);
                    resp = next;
                }
                Err(_) => break,
            }
        }
        Ok(tracks)
    }

    pub fn library_playlists(&self) -> Result<Vec<Playlist>, String> {
        let mut resp = self.post("browse", json!({ "browseId": "FEmusic_liked_playlists" }))?;
        let mut list = parse_playlists(&resp);
        for _ in 0..10 {
            let Some(token) = continuation_token(&resp) else { break };
            let Ok(next) = self.post("browse", json!({ "continuation": token })) else { break };
            let more = parse_playlists(&next);
            if more.is_empty() {
                break;
            }
            list.extend(more);
            resp = next;
        }
        Ok(list)
    }

    /// "Mix": fila automatica baseada numa musica (o "Iniciar radio" do app).
    pub fn mix(&self, video_id: &str) -> Result<Vec<Track>, String> {
        let resp = self.post(
            "next",
            json!({
                "videoId": video_id,
                "playlistId": format!("RDAMVM{video_id}"),
                "isAudioOnly": true,
                "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
                "enablePersistentPlaylistPanel": true,
                "watchEndpointMusicSupportedConfigs": {
                    "watchEndpointMusicConfig": {
                        "hasPersistentPlaylistPanel": true,
                        "musicVideoType": "MUSIC_VIDEO_TYPE_ATV"
                    }
                },
            }),
        )?;
        Ok(parse_queue(&resp))
    }

    /// Pagina inicial. Logado, e a home personalizada da conta; sem login, a home
    /// generica do YouTube Music mais algumas prateleiras sorteadas por tema.
    pub fn home_feed(&self) -> Result<Vec<Shelf>, String> {
        let main = self.home();
        let want_random = !self.is_logged_in() || main.as_ref().map_or(true, |m| m.is_empty());
        let mut shelves = if want_random { self.discover(3) } else { Vec::new() };
        match main {
            Ok(m) => shelves.extend(m),
            Err(e) if shelves.is_empty() => return Err(e),
            Err(_) => {}
        }
        Ok(shelves)
    }

    fn home(&self) -> Result<Vec<Shelf>, String> {
        let mut resp = self.post("browse", json!({ "browseId": "FEmusic_home" }))?;
        let mut shelves = parse_home(&resp);
        // A home logada vem em blocos: segue a continuacao algumas vezes.
        for _ in 0..2 {
            let Some(token) = continuation_token(&resp) else { break };
            match self.post("browse", json!({ "continuation": token })) {
                Ok(next) => {
                    shelves.extend(parse_home(&next));
                    resp = next;
                }
                Err(_) => break,
            }
        }
        Ok(shelves)
    }

    /// `count` prateleiras de musicas, cada uma de um tema sorteado. Temas cuja busca
    /// falha ou volta quase vazia ficam de fora.
    pub fn discover(&self, count: usize) -> Vec<Shelf> {
        let mut seeds = DISCOVER_SEEDS.to_vec();
        util::shuffle_in_place(&mut seeds);
        seeds.truncate(count);
        std::thread::scope(|scope| {
            let jobs: Vec<_> = seeds.iter().map(|&seed| scope.spawn(move || (seed, self.search(seed)))).collect();
            jobs.into_iter()
                .filter_map(|job| job.join().ok())
                .filter_map(|(seed, found)| {
                    let items: Vec<HomeItem> = found.ok()?.into_iter().take(15).map(HomeItem::Song).collect();
                    (items.len() >= 4).then(|| Shelf { strapline: "SUGESTÕES PARA COMEÇAR".into(), title: seed.to_string(), items })
                })
                .collect()
        })
    }

    /// Curtir (`true`) ou tirar a curtida (`false`). Curtir tambem poe a faixa na
    /// playlist real "Músicas que você curtiu" da conta.
    pub fn set_liked(&self, video_id: &str, liked: bool) -> Result<(), String> {
        self.need_login()?;
        let endpoint = if liked { "like/like" } else { "like/removelike" };
        let resp = self.post(endpoint, json!({ "target": { "videoId": video_id } }))?;
        check_edit(&resp)
    }

    /// Poe a faixa numa playlist da conta (`playlist_id` sem o prefixo `VL`).
    pub fn add_to_playlist(&self, playlist_id: &str, video_id: &str) -> Result<(), String> {
        self.need_login()?;
        let resp = self.post(
            "browse/edit_playlist",
            json!({
                "playlistId": playlist_id,
                "actions": [{
                    "action": "ACTION_ADD_VIDEO",
                    "addedVideoId": video_id,
                    "dedupeOption": "DEDUPE_OPTION_SKIP",
                }],
            }),
        )?;
        check_edit(&resp)
    }

    /// Cria uma playlist na conta, ja com `video_ids`. Devolve o id (`PL...`).
    pub fn create_playlist(&self, title: &str, description: &str, privacy: Privacy, video_ids: &[String]) -> Result<String, String> {
        self.need_login()?;
        let resp = self.post(
            "playlist/create",
            json!({ "title": title, "description": description, "privacyStatus": privacy.api(), "videoIds": video_ids }),
        )?;
        check_edit(&resp)?;
        resp.get("playlistId")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "O YouTube Music não confirmou a criação da playlist.".to_string())
    }

    fn need_login(&self) -> Result<(), String> {
        if self.is_logged_in() { Ok(()) } else { Err("Conecte sua conta do YouTube para fazer isso.".to_string()) }
    }

    /// Nome da conta conectada, se a API devolver.
    pub fn account_name(&self) -> Option<String> {
        if self.auth.is_none() {
            return None;
        }
        let resp = self.post("account/account_menu", json!({})).ok()?;
        let mut found = Vec::new();
        find_all(&resp, "activeAccountHeaderRenderer", &mut found);
        let header = found.first()?;
        text_of(header.pointer("/accountName")?)
    }
}

/// Respostas de escrita (curtir, editar playlist): erro explicito ou status que nao
/// seja sucesso viram `Err`. Resposta sem nenhum dos dois campos conta como sucesso.
fn check_edit(resp: &Value) -> Result<(), String> {
    if let Some(msg) = resp.pointer("/error/message").and_then(Value::as_str) {
        return Err(msg.to_string());
    }
    match resp.get("status").and_then(Value::as_str) {
        Some(s) if !s.contains("SUCCEEDED") => Err(format!("O YouTube Music recusou a alteração ({s}).")),
        _ => Ok(()),
    }
}

fn friendly(e: &ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401) | ureq::Error::StatusCode(403) => {
            "Sessao expirada: conecte a conta de novo.".to_string()
        }
        other => format!("Falha de rede: {other}"),
    }
}

// ---------------------------------------------------------------- parsing

/// Coleta, em ordem, todo valor guardado sob a chave `key` em qualquer nivel.
pub(crate) fn find_all<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                if k == key {
                    out.push(child);
                } else {
                    find_all(child, key, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|i| find_all(i, key, out)),
        _ => {}
    }
}

fn runs(v: &Value) -> Vec<&Value> {
    v.pointer("/runs")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

fn run_text(run: &Value) -> &str {
    run.get("text").and_then(Value::as_str).unwrap_or("")
}

fn text_of(v: &Value) -> Option<String> {
    let s: String = runs(v).iter().map(|r| run_text(r)).collect();
    (!s.is_empty()).then_some(s)
}

fn page_type(run: &Value) -> &str {
    run.pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// `3:45` / `1:02:03` -> segundos.
pub fn parse_duration(s: &str) -> Option<u32> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut total = 0u32;
    for p in parts {
        total = total * 60 + p.parse::<u32>().ok()?;
    }
    Some(total)
}

fn best_thumb(v: Option<&Value>) -> String {
    v.and_then(Value::as_array)
        .and_then(|a| a.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(|u| u.replace("http://", "https://"))
        .unwrap_or_default()
}

/// Separa artistas / album / duracao de uma linha de "runs" (`a • b • 3:45`).
fn split_meta(all_runs: &[&Value]) -> (String, String, u32) {
    let mut artists = Vec::new();
    let mut album = String::new();
    let mut duration = 0;
    let mut plain: Vec<String> = Vec::new();
    for r in all_runs {
        let t = run_text(r).trim();
        if t.is_empty() || t == "•" || t == "&" || t == "," {
            continue;
        }
        if let Some(d) = parse_duration(t) {
            duration = d;
            continue;
        }
        match page_type(r) {
            "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => artists.push(t.to_string()),
            "MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK" => album = t.to_string(),
            _ => plain.push(t.to_string()),
        }
    }
    // Sem links de navegacao (alguns layouts): usa o texto na ordem.
    if artists.is_empty() {
        let plain: Vec<String> = plain
            .into_iter()
            .filter(|p| !matches!(p.as_str(), "Song" | "Música" | "Video" | "Vídeo"))
            .collect();
        if let Some(first) = plain.first() {
            artists.push(first.clone());
        }
        if album.is_empty() {
            if let Some(second) = plain.get(1) {
                album = second.clone();
            }
        }
    }
    (artists.join(", "), album, duration)
}

fn parse_list_item(r: &Value) -> Option<Track> {
    let video_id = r
        .pointer("/playlistItemData/videoId")
        .or_else(|| r.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)?
        .to_string();
    let cols = r.get("flexColumns")?.as_array()?;
    let col_runs = |i: usize| -> Vec<&Value> {
        cols.get(i)
            .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
            .map(runs)
            .unwrap_or_default()
    };
    let title: String = col_runs(0).iter().map(|r| run_text(r)).collect();
    if title.is_empty() {
        return None;
    }
    let mut meta_runs: Vec<&Value> = Vec::new();
    for i in 1..cols.len() {
        meta_runs.extend(col_runs(i));
        // Separador entre colunas para nao colar artista com album.
    }
    let (artists, album, mut duration) = split_meta(&meta_runs);
    if duration == 0 {
        duration = r
            .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/runs/0/text")
            .and_then(Value::as_str)
            .and_then(parse_duration)
            .unwrap_or(0);
    }
    Some(Track {
        video_id,
        title,
        artists,
        album,
        duration_secs: duration,
        thumb: best_thumb(r.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")),
    })
}

fn parse_panel_item(r: &Value) -> Option<Track> {
    let video_id = r.get("videoId")?.as_str()?.to_string();
    let title = text_of(r.get("title")?)?;
    let byline = r.get("longBylineText").map(runs).unwrap_or_default();
    // longBylineText: artistas • album • ano. O ano vira "album" se nao houver link.
    let (artists, album, _) = split_meta(&byline);
    let duration = r
        .get("lengthText")
        .and_then(text_of)
        .and_then(|t| parse_duration(&t))
        .unwrap_or(0);
    Some(Track {
        video_id,
        title,
        artists,
        album: if album.chars().all(|c| c.is_ascii_digit()) { String::new() } else { album },
        duration_secs: duration,
        thumb: best_thumb(r.pointer("/thumbnail/thumbnails")),
    })
}

struct Album {
    title: String,
    artist: String,
}

fn album_header(resp: &Value) -> Option<Album> {
    let mut headers = Vec::new();
    find_all(resp, "musicResponsiveHeaderRenderer", &mut headers);
    let header = headers.first()?;
    Some(Album {
        title: header.get("title").and_then(text_of)?,
        artist: header.get("straplineTextOne").and_then(text_of).unwrap_or_default(),
    })
}

/// Faixas de um album. A coluna de artista costuma vir vazia (vale o artista do album) e
/// a seguinte traz a contagem de reproducoes, que o leitor generico confundiria com ele.
fn parse_album_tracks(resp: &Value, album: &Album) -> Vec<Track> {
    let mut items = Vec::new();
    find_all(resp, "musicResponsiveListItemRenderer", &mut items);
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .filter_map(|r| {
            let mut track = parse_list_item(r)?;
            let own = r.pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text").map(runs).unwrap_or_default();
            let (artists, _, _) = split_meta(&own);
            track.artists = if artists.is_empty() { album.artist.clone() } else { artists };
            track.album = album.title.clone();
            Some(track)
        })
        .filter(|t| seen.insert(t.video_id.clone()))
        .collect()
}

/// Musicas de uma resposta de busca / playlist / curtidas.
pub fn parse_tracks(resp: &Value) -> Vec<Track> {
    let mut items = Vec::new();
    find_all(resp, "musicResponsiveListItemRenderer", &mut items);
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .filter_map(parse_list_item)
        .filter(|t| seen.insert(t.video_id.clone()))
        .collect()
}

/// Fila de uma resposta do endpoint `next` (mix / radio).
pub fn parse_queue(resp: &Value) -> Vec<Track> {
    let mut items = Vec::new();
    find_all(resp, "playlistPanelVideoRenderer", &mut items);
    items.into_iter().filter_map(parse_panel_item).collect()
}

pub fn parse_playlists(resp: &Value) -> Vec<Playlist> {
    let mut items = Vec::new();
    find_all(resp, "musicTwoRowItemRenderer", &mut items);
    items
        .into_iter()
        .filter_map(|r| {
            let browse_id = r
                .pointer("/navigationEndpoint/browseEndpoint/browseId")?
                .as_str()?
                .to_string();
            // "VL..." sao playlists; albuns (MPRE...) ficam de fora.
            if !browse_id.starts_with("VL") {
                return None;
            }
            Some(Playlist {
                browse_id,
                title: text_of(r.get("title")?)?,
                subtitle: r.get("subtitle").and_then(text_of).unwrap_or_default(),
                thumb: best_thumb(r.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails")),
            })
        })
        .collect()
}

/// Prateleiras (carrosseis) de uma resposta da home.
pub fn parse_home(resp: &Value) -> Vec<Shelf> {
    let mut carousels = Vec::new();
    find_all(resp, "musicCarouselShelfRenderer", &mut carousels);
    carousels
        .into_iter()
        .filter_map(|c| {
            let header = c.pointer("/header/musicCarouselShelfBasicHeaderRenderer");
            let title = header.and_then(|h| h.get("title")).and_then(text_of).unwrap_or_default();
            let strapline = header.and_then(|h| h.get("strapline")).and_then(text_of).unwrap_or_default();
            let items: Vec<HomeItem> =
                c.get("contents")?.as_array()?.iter().filter_map(parse_home_item).collect();
            (!items.is_empty() && !title.is_empty()).then_some(Shelf { strapline, title, items })
        })
        .collect()
}

fn parse_home_item(v: &Value) -> Option<HomeItem> {
    if let Some(r) = v.get("musicResponsiveListItemRenderer") {
        return parse_list_item(r).map(HomeItem::Song);
    }
    let r = v.get("musicTwoRowItemRenderer")?;
    let nav = r.get("navigationEndpoint")?;
    let title = text_of(r.get("title")?)?;
    let thumb = best_thumb(r.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"));
    let subtitle_runs = r.get("subtitle").map(runs).unwrap_or_default();
    let subtitle = r.get("subtitle").and_then(text_of).unwrap_or_default();

    // Musica ou clipe: toca direto.
    if let Some(video_id) = nav.pointer("/watchEndpoint/videoId").and_then(Value::as_str) {
        let (artists, album, duration_secs) = split_meta(&subtitle_runs);
        return Some(HomeItem::Song(Track { video_id: video_id.to_string(), title, artists, album, duration_secs, thumb }));
    }
    // Mix / radio: abre como playlist.
    if let Some(id) = nav.pointer("/watchPlaylistEndpoint/playlistId").and_then(Value::as_str) {
        return Some(HomeItem::Playlist(Playlist { browse_id: format!("VL{id}"), title, subtitle, thumb }));
    }
    // Playlist ou album. Artistas e canais ficam de fora (nao ha pagina para eles).
    let browse_id = nav.pointer("/browseEndpoint/browseId").and_then(Value::as_str)?;
    let page = nav
        .pointer("/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(Value::as_str)
        .unwrap_or("");
    matches!(page, "MUSIC_PAGE_TYPE_PLAYLIST" | "MUSIC_PAGE_TYPE_ALBUM")
        .then(|| HomeItem::Playlist(Playlist { browse_id: browse_id.to_string(), title, subtitle, thumb }))
}

fn continuation_token(resp: &Value) -> Option<String> {
    let mut found = Vec::new();
    find_all(resp, "continuationCommand", &mut found);
    if let Some(t) = found.first().and_then(|c| c.get("token")).and_then(Value::as_str) {
        return Some(t.to_string());
    }
    found.clear();
    find_all(resp, "nextContinuationData", &mut found);
    found
        .first()
        .and_then(|c| c.get("continuation"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Ajusta a URL da capa para o tamanho que a UI realmente usa.
pub fn thumb_url(url: &str, size: u32) -> String {
    // lh3.googleusercontent.com/...=w226-h226-l90-rj  ->  =w{size}-h{size}-l90-rj
    if let Some(pos) = url.rfind("=w") {
        let rest = &url[pos + 2..];
        if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            let tail = rest.find("-l").map(|i| &rest[i..]).unwrap_or("");
            return format!("{}=w{size}-h{size}{tail}", &url[..pos]);
        }
    }
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(parse_duration("3:45"), Some(225));
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(parse_duration("Song"), None);
    }

    #[test]
    fn thumb_resize() {
        assert_eq!(
            thumb_url("https://lh3.googleusercontent.com/abc=w226-h226-l90-rj", 96),
            "https://lh3.googleusercontent.com/abc=w96-h96-l90-rj"
        );
        assert_eq!(thumb_url("https://i.ytimg.com/vi/x/a.jpg", 96), "https://i.ytimg.com/vi/x/a.jpg");
    }

    #[test]
    fn parses_search_item() {
        let item = json!({
          "musicResponsiveListItemRenderer": {
            "playlistItemData": {"videoId": "dQw4w9WgXcQ"},
            "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [
                {"url": "https://a/1=w60-h60"}, {"url": "https://a/1=w120-h120"}]}}},
            "flexColumns": [
              {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Never Gonna Give You Up"}]}}},
              {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                {"text": "Rick Astley", "navigationEndpoint": {"browseEndpoint": {"browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}},
                {"text": " • "},
                {"text": "Whenever You Need Somebody", "navigationEndpoint": {"browseEndpoint": {"browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ALBUM"}}}}},
                {"text": " • "},
                {"text": "3:33"}]}}}
            ]
          }
        });
        let tracks = parse_tracks(&item);
        assert_eq!(tracks.len(), 1);
        let t = &tracks[0];
        assert_eq!(t.video_id, "dQw4w9WgXcQ");
        assert_eq!(t.artists, "Rick Astley");
        assert_eq!(t.album, "Whenever You Need Somebody");
        assert_eq!(t.duration_secs, 213);
        assert!(t.thumb.ends_with("w120-h120"));
    }

    #[test]
    fn parses_panel_item() {
        let item = json!({"playlistPanelVideoRenderer": {
            "videoId": "abc12345678",
            "title": {"runs": [{"text": "Faixa"}]},
            "longBylineText": {"runs": [{"text": "Fulano"}, {"text": " • "}, {"text": "2020"}]},
            "lengthText": {"runs": [{"text": "4:10"}]},
            "thumbnail": {"thumbnails": [{"url": "https://a/x"}]}
        }});
        let q = parse_queue(&item);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].title, "Faixa");
        assert_eq!(q[0].duration_secs, 250);
    }

    #[test]
    fn parses_home_shelves() {
        let resp = json!({"contents": {"x": [
          {"musicCarouselShelfRenderer": {
            "header": {"musicCarouselShelfBasicHeaderRenderer": {
                "strapline": {"runs": [{"text": "FULANO"}]},
                "title": {"runs": [{"text": "Ouvir de novo"}]}}},
            "contents": [
              {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Inner Light"}]},
                "subtitle": {"runs": [{"text": "Música"}, {"text": " • "}, {"text": "Elderbrook"}]},
                "navigationEndpoint": {"watchEndpoint": {"videoId": "abc12345678"}},
                "thumbnailRenderer": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://a/t"}]}}}}},
              {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Relax FM"}]},
                "subtitle": {"runs": [{"text": "Ed Sheeran"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "VLRDCLAKabc", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_PLAYLIST"}}}}}},
              {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Replay Mix"}]},
                "subtitle": {"runs": [{"text": "Mix"}]},
                "navigationEndpoint": {"watchPlaylistEndpoint": {"playlistId": "RDTMAKxyz"}}}},
              {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Kygo"}]},
                "subtitle": {"runs": [{"text": "7 mi de inscritos"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "UCabc", "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}}}}}}
            ]}},
          {"musicCarouselShelfRenderer": {"contents": []}}
        ]}});
        let shelves = parse_home(&resp);
        assert_eq!(shelves.len(), 1, "prateleira vazia ou sem titulo nao entra");
        let s = &shelves[0];
        assert_eq!((s.strapline.as_str(), s.title.as_str()), ("FULANO", "Ouvir de novo"));
        assert_eq!(s.items.len(), 3, "artista fica de fora");
        match &s.items[0] {
            HomeItem::Song(t) => assert_eq!((t.video_id.as_str(), t.title.as_str(), t.artists.as_str()), ("abc12345678", "Inner Light", "Elderbrook")),
            other => panic!("esperava musica, veio {other:?}"),
        }
        match &s.items[1] {
            HomeItem::Playlist(p) => assert_eq!(p.browse_id, "VLRDCLAKabc"),
            other => panic!("esperava playlist, veio {other:?}"),
        }
        match &s.items[2] {
            HomeItem::Playlist(p) => assert_eq!(p.browse_id, "VLRDTMAKxyz"),
            other => panic!("esperava mix, veio {other:?}"),
        }
    }

    #[test]
    fn album_rows_take_artist_and_album_from_the_header() {
        let column = |runs: Value| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } });
        let row = |id: &str, artist: Value| {
            json!({ "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": id },
                "flexColumns": [column(json!([{ "text": "Faixa" }])), column(artist), column(json!([{ "text": "Tocou 352 mi vezes" }]))],
                "fixedColumns": [{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "4:21" }] } } }],
            } })
        };
        let resp = json!({
            "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Abbey Road" }] }, "straplineTextOne": { "runs": [{ "text": "The Beatles" }] } } },
            "rows": [row("a", json!([])), row("b", json!([{ "text": "Convidado" }]))],
        });
        let tracks = parse_album_tracks(&resp, &album_header(&resp).unwrap());
        assert_eq!(tracks.len(), 2);
        assert_eq!((tracks[0].artists.as_str(), tracks[0].album.as_str(), tracks[0].duration_secs), ("The Beatles", "Abbey Road", 261));
        assert_eq!(tracks[1].artists, "Convidado");
    }

    #[test]
    #[ignore]
    fn live_album() {
        let tracks = Client::new(None).playlist("MPREb_LQwx7Jq6u9H").unwrap();
        for t in tracks.iter().take(3) {
            println!("{} | {} | {} | {}s", t.title, t.artists, t.album, t.duration_secs);
        }
        assert!(tracks.iter().all(|t| !t.artists.contains("vezes") && !t.album.is_empty()));
    }

    #[test]
    fn edit_responses() {
        assert!(check_edit(&json!({"status": "STATUS_SUCCEEDED"})).is_ok());
        assert!(check_edit(&json!({"responseContext": {}})).is_ok());
        assert!(check_edit(&json!({"status": "STATUS_FAILED"})).is_err());
        assert_eq!(check_edit(&json!({"error": {"message": "Sem permissão"}})), Err("Sem permissão".to_string()));
    }

    /// Chama a API de verdade (sem login). Rode com `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_search() {
        let c = Client::new(None);
        let tracks = c.search("daft punk around the world").expect("busca");
        assert!(!tracks.is_empty(), "busca vazia");
        for t in tracks.iter().take(5) {
            println!("{} | {} | {} | {}s", t.video_id, t.title, t.artists, t.duration_secs);
        }
        let mix = c.mix(&tracks[0].video_id).expect("mix");
        assert!(!mix.is_empty(), "mix vazio");
    }

    /// Home e sugestoes sorteadas, sem login. Rode com `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_home() {
        let c = Client::new(None);
        let shelves = c.home_feed().expect("home");
        assert!(shelves.len() >= 3, "poucas prateleiras: {}", shelves.len());
        for s in &shelves {
            println!("{} | {} ({} itens)", s.strapline, s.title, s.items.len());
        }
    }
}
