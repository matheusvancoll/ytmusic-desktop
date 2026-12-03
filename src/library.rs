//! Playlists locais: ficam em `%LOCALAPPDATA%\ytmusic\playlists.json`, funcionam sem
//! conta conectada e nao dependem do YouTube Music.

use crate::util;
use crate::ytm::Track;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Prefixo do `browse_id` com que uma playlist local aparece na UI (que reaproveita
/// `ytm::Playlist` para as playlists da conta e as locais).
pub const LOCAL_PREFIX: &str = "local:";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalPlaylist {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Cor da capa gerada. Sem ela, a UI usa a capa da primeira musica.
    pub cover: Option<u8>,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub playlists: Vec<LocalPlaylist>,
}

fn file() -> PathBuf {
    util::data_dir().join("playlists.json")
}

impl Library {
    pub fn load() -> Library {
        std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// Grava em arquivo temporario e renomeia, para um crash no meio nao corromper a lista.
    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let path = file();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("Não foi possível salvar as playlists: {e}"))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("Não foi possível salvar as playlists: {e}"))
    }

    pub fn get(&self, id: &str) -> Option<&LocalPlaylist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut LocalPlaylist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    /// Cria uma playlist vazia e devolve o id. Nome vazio vira "Nova playlist".
    pub fn create(&mut self, name: &str) -> String {
        let name = name.trim();
        let name = if name.is_empty() { "Nova playlist" } else { name };
        let mut stamp = util::unix_millis();
        let id = loop {
            let candidate = format!("p{stamp}");
            if self.get(&candidate).is_none() {
                break candidate;
            }
            stamp += 1;
        };
        self.playlists.push(LocalPlaylist { id: id.clone(), name: name.to_string(), ..LocalPlaylist::default() });
        id
    }

    pub fn set_details(&mut self, id: &str, description: &str, cover: Option<u8>) {
        if let Some(p) = self.get_mut(id) {
            p.description = description.trim().to_string();
            p.cover = cover;
        }
    }

    /// Acrescenta a faixa no fim. `false` se ela ja estava na playlist (ou se o id nao existe).
    pub fn add_track(&mut self, id: &str, track: &Track) -> bool {
        let Some(p) = self.get_mut(id) else { return false };
        if p.tracks.iter().any(|t| t.video_id == track.video_id) {
            return false;
        }
        p.tracks.push(track.clone());
        true
    }

    pub fn remove_track(&mut self, id: &str, video_id: &str) {
        if let Some(p) = self.get_mut(id) {
            p.tracks.retain(|t| t.video_id != video_id);
        }
    }

    pub fn rename(&mut self, id: &str, name: &str) {
        let name = name.trim();
        if let (Some(p), false) = (self.get_mut(id), name.is_empty()) {
            p.name = name.to_string();
        }
    }

    pub fn delete(&mut self, id: &str) {
        self.playlists.retain(|p| p.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track { video_id: id.into(), title: format!("Faixa {id}"), artists: "Artista".into(), ..Track::default() }
    }

    #[test]
    fn creates_adds_and_removes() {
        let mut lib = Library::default();
        let id = lib.create("  Treino  ");
        assert_eq!(lib.get(&id).unwrap().name, "Treino");
        assert!(lib.add_track(&id, &track("a")));
        assert!(lib.add_track(&id, &track("b")));
        assert!(!lib.add_track(&id, &track("a")), "a mesma faixa nao entra duas vezes");
        assert!(!lib.add_track("nao-existe", &track("c")));
        lib.remove_track(&id, "a");
        let ids: Vec<_> = lib.get(&id).unwrap().tracks.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, ["b"]);
    }

    #[test]
    fn ids_are_unique_even_in_the_same_millisecond() {
        let mut lib = Library::default();
        let ids: Vec<_> = (0..50).map(|_| lib.create("x")).collect();
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len());
    }

    #[test]
    fn rename_and_delete() {
        let mut lib = Library::default();
        let id = lib.create("");
        assert_eq!(lib.get(&id).unwrap().name, "Nova playlist");
        lib.rename(&id, "Estudo");
        assert_eq!(lib.get(&id).unwrap().name, "Estudo");
        lib.rename(&id, "   ");
        assert_eq!(lib.get(&id).unwrap().name, "Estudo", "nome vazio nao renomeia");
        lib.delete(&id);
        assert!(lib.get(&id).is_none());
    }

    #[test]
    fn survives_a_json_round_trip() {
        let mut lib = Library::default();
        let id = lib.create("Mix");
        lib.add_track(&id, &Track { duration_secs: 213, album: "Álbum".into(), ..track("a") });
        lib.set_details(&id, "  Para a estrada  ", Some(2));
        assert_eq!(lib.get(&id).unwrap().description, "Para a estrada");
        let back: Library = serde_json::from_str(&serde_json::to_string(&lib).unwrap()).unwrap();
        assert_eq!(back.playlists, lib.playlists);
        // Arquivo antigo/parcial: campos que faltam nao derrubam a leitura das faixas.
        assert!(serde_json::from_str::<Library>("{}").unwrap().playlists.is_empty());
    }
}
