use super::*;
use crate::storage::TranslateTextResult;
use serde_json::Value;

enum TranslateCandidate {
  ProtocolAccount {
    key: AccountKey,
    alias: String,
    provider_label: &'static str,
    proxy: Option<Url>,
    timezone: Option<String>,
  },
  ExternalAgent(crate::storage::ExternalAgentRecord),
}

fn supports_protocol_translation(pid: &ProviderId) -> bool {
  pid.is_muse() || pid.is_hark() || pid.is_cue() || pid.is_xiaodou() || pid.is_dot()
}

fn provider_short_label(pid: &ProviderId) -> &'static str {
  if pid.is_muse() {
    "Muse"
  } else if pid.is_hark() {
    "Hark"
  } else if pid.is_cue() {
    "Cue"
  } else if pid.is_xiaodou() {
    "Xiaodou"
  } else if pid.is_dot() {
    "Dot"
  } else {
    "Agent"
  }
}

fn translate_thread_urls_map() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
  static TRANSLATE_THREAD_URLS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, String>>,
  > = std::sync::OnceLock::new();
  TRANSLATE_THREAD_URLS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn translate_thread_cache_key(provider_id: &ProviderId, uuid: &str) -> String {
  format!(
    "{}:{}",
    provider_id.as_str().to_ascii_lowercase(),
    uuid.trim().to_ascii_lowercase()
  )
}

impl SessionManager {
  pub async fn upsert_note(
    &self,
    app: &AppHandle,
    raw_id: Option<&str>,
    raw_title: &str,
    raw_content: &str,
    raw_tags: Vec<String>,
    pinned: bool,
    raw_source_label: Option<&str>,
  ) -> Result<ManagerSnapshot, String> {
    let trimmed_title: String = raw_title.trim().chars().take(120).collect();
    let content: String = raw_content.trim_end().chars().take(50_000).collect();
    if trimmed_title.is_empty() && content.trim().is_empty() {
      return Err("Note title and body must not both be empty".to_string());
    }
    let title = if trimmed_title.is_empty() {
      content
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.trim_start_matches(['#', '-', '*', ' ']).chars().take(36).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Untitled note".to_string())
    } else {
      trimmed_title
    };

    let mut tags: Vec<String> = Vec::new();
    for raw_tag in raw_tags {
      let clean: String = raw_tag.trim().chars().take(24).collect();
      if !clean.is_empty() && !tags.iter().any(|t| t.eq_ignore_ascii_case(&clean)) {
        tags.push(clean);
        if tags.len() >= 10 {
          break;
        }
      }
    }
    let source_label = raw_source_label
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(|s| s.chars().take(80).collect::<String>());
    let clean_id = raw_id.map(str::trim).filter(|s| !s.is_empty());
    let now = now_ms();

    let snap = {
      let mut locked = self.inner.lock().await;
      if let Some(id_val) = clean_id {
        if let Some(existing) = locked.store.notes.iter_mut().find(|n| n.id == id_val) {
          existing.title = title.clone();
          existing.content = content;
          existing.tags = tags;
          existing.pinned = pinned;
          if source_label.is_some() {
            existing.source_label = source_label;
          }
          existing.updated_at_ms = now;
        } else {
          locked.store.notes.push(NoteRecord {
            id: id_val.to_string(),
            title: title.clone(),
            content,
            tags,
            pinned,
            source_label,
            created_at_ms: now,
            updated_at_ms: now,
          });
        }
      } else {
        locked.store.notes.push(NoteRecord {
          id: Uuid::new_v4().hyphenated().to_string(),
          title: title.clone(),
          content,
          tags,
          pinned,
          source_label,
          created_at_ms: now,
          updated_at_ms: now,
        });
      }
      locked.store.notes.sort_by(|a, b| {
        b.pinned
          .cmp(&a.pinned)
          .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
      });
      if locked.store.notes.len() > 500 {
        locked.store.notes.truncate(500);
      }
      locked.persist_metadata()?;
      self.mark_store_dirty();
      let saved_note = locked
        .store
        .notes
        .iter()
        .find(|n| n.title == title && n.updated_at_ms == now)
        .cloned();
      if let Some(note) = saved_note {
        let note_id = note.id.clone();
        Self::spawn_self_hosted_event_push(
          app,
          &locked.store.settings.webdav,
          &self.self_hosted_rt,
          "note_upsert",
          note_id,
          crate::self_hosted_sync::SyncEventPayload::NoteUpsert { note },
        );
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn delete_note(
    &self,
    app: &AppHandle,
    note_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let clean_id = note_id.trim();
    let snap = {
      let mut locked = self.inner.lock().await;
      let before = locked.store.notes.len();
      locked.store.notes.retain(|n| n.id != clean_id);
      if locked.store.notes.len() != before {
        locked.persist_metadata()?;
        self.mark_store_dirty();
        Self::spawn_self_hosted_event_push(
          app,
          &locked.store.settings.webdav,
          &self.self_hosted_rt,
          "note_delete",
          clean_id.to_string(),
          crate::self_hosted_sync::SyncEventPayload::NoteDelete {
            note_id: clean_id.to_string(),
            deleted_at_ms: now_ms(),
          },
        );
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn export_note_markdown(
    &self,
    app: &AppHandle,
    note_id: &str,
  ) -> Result<ExportChatMarkdownResponse, String> {
    let note = {
      let locked = self.inner.lock().await;
      locked
        .store
        .notes
        .iter()
        .find(|n| n.id == note_id.trim())
        .cloned()
        .ok_or_else(|| "No matching note found".to_string())?
    };
    let mut md = format!("# {}\n\n", note.title);
    if !note.tags.is_empty() {
      md.push_str(&format!("Tags: {}\n\n", note.tags.join(", ")));
    }
    if let Some(ref src) = note.source_label {
      md.push_str(&format!("Source: {src}\n\n"));
    }
    md.push_str(&note.content);
    let raw_name = if note.title.trim().is_empty() {
      "note.md".to_string()
    } else {
      format!("{}.md", note.title.trim())
    };
    self.export_chat_markdown(app, &raw_name, &md).await
  }

  pub(super) fn sort_notes_vec(notes: &mut Vec<NoteRecord>) {
    notes.sort_by(|a, b| {
      b.pinned
        .cmp(&a.pinned)
        .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
    });
    if notes.len() > 500 {
      notes.truncate(500);
    }
  }

  pub async fn set_ai_note_access(
    &self,
    app: &AppHandle,
    enabled: bool,
  ) -> Result<ManagerSnapshot, String> {
    let snap = {
      let mut locked = self.inner.lock().await;
      if locked.store.settings.ai_note_access_enabled != enabled {
        locked.store.settings.ai_note_access_enabled = enabled;
        locked.persist_metadata()?;
        self.mark_store_dirty();
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub(super) fn find_message_mut_locked<'a>(
    store: &'a mut AccountsStoreFile,
    scope: &str,
    target_id: &str,
    msg_id: &str,
  ) -> Option<&'a mut GroupChatMessage> {
    match scope.trim() {
      "group" => store
        .group_chats
        .iter_mut()
        .find(|g| g.id == target_id.trim())
        .and_then(|g| g.messages.iter_mut().find(|m| m.id == msg_id)),
      "direct" => {
        let (raw_pid, raw_uuid) = target_id.trim().split_once(':')?;
        let pid = ProviderId::parse(raw_pid)?;
        let uuid = normalize_uuid(raw_uuid)?;
        let chat = store.cue_direct_chats.iter_mut().find(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &pid && c.account_uuid == uuid
        })?;
        if let Some(pos) = chat.messages.iter().position(|m| m.id == msg_id) {
          return Some(&mut chat.messages[pos]);
        }
        for topic in &mut chat.archived_topics {
          if let Some(pos) = topic.messages.iter().position(|m| m.id == msg_id) {
            return Some(&mut topic.messages[pos]);
          }
        }
        None
      }
      _ => None,
    }
  }

  pub(crate) fn apply_parsed_note_actions_locked(
    store: &mut AccountsStoreFile,
    parsed: Vec<note_agent::ParsedNoteAction>,
    source_label: &str,
    allow_read_followup: bool,
  ) -> (Vec<AiNoteActionRecord>, Vec<(String, String, String)>, bool) {
    let now = now_ms();
    let clean_source = source_label
      .trim()
      .chars()
      .take(80)
      .collect::<String>();
    let source_opt = if clean_source.is_empty() {
      None
    } else {
      Some(clean_source)
    };

    let mut records = Vec::new();
    let mut read_payloads = Vec::new();
    let mut store_mutated = false;

    for act in parsed {
      let action_id = Uuid::new_v4().hyphenated().to_string();
      match act.kind {
        AiNoteActionKind::Create => {
          let raw_content = act
            .content
            .unwrap_or_default()
            .trim_end()
            .chars()
            .take(50_000)
            .collect::<String>();
          let raw_title = act
            .title
            .unwrap_or_default()
            .trim()
            .chars()
            .take(120)
            .collect::<String>();
          if raw_title.is_empty() && raw_content.trim().is_empty() {
            records.push(AiNoteActionRecord {
              id: action_id,
              kind: AiNoteActionKind::Create,
              status: AiNoteActionStatus::Error,
              note_id: None,
              title: "New note".to_string(),
              content: String::new(),
              tags: Vec::new(),
              pinned: act.pinned,
              previous_note: None,
              summary: None,
              error: Some("Note title and body are both empty".to_string()),
            });
            continue;
          }
          let title = if raw_title.is_empty() {
            raw_content
              .lines()
              .map(str::trim)
              .find(|l| !l.is_empty())
              .map(|l| l.trim_start_matches(['#', '-', '*', ' ']).chars().take(36).collect::<String>())
              .filter(|s| !s.is_empty())
              .unwrap_or_else(|| "AI new note".to_string())
          } else {
            raw_title
          };
          let tags = act.tags.unwrap_or_default();
          let pinned = act.pinned.unwrap_or(false);
          let new_id = Uuid::new_v4().hyphenated().to_string();
          store.notes.push(NoteRecord {
            id: new_id.clone(),
            title: title.clone(),
            content: raw_content.clone(),
            tags: tags.clone(),
            pinned,
            source_label: source_opt.clone(),
            created_at_ms: now,
            updated_at_ms: now,
          });
          Self::sort_notes_vec(&mut store.notes);
          store_mutated = true;
          records.push(AiNoteActionRecord {
            id: action_id,
            kind: AiNoteActionKind::Create,
            status: AiNoteActionStatus::Executed,
            note_id: Some(new_id),
            title,
            content: raw_content,
            tags,
            pinned: Some(pinned),
            previous_note: None,
            summary: Some("Note automatically created".to_string()),
            error: None,
          });
        }
        AiNoteActionKind::Append => {
          let append_body = act
            .content
            .unwrap_or_default()
            .trim()
            .chars()
            .take(50_000)
            .collect::<String>();
          let target_id = note_agent::resolve_target_note(
            &store.notes,
            act.note_id.as_deref(),
            act.title.as_deref(),
          )
          .map(|n| n.id.clone());
          let Some(tid) = target_id else {
            records.push(AiNoteActionRecord {
              id: action_id,
              kind: AiNoteActionKind::Append,
              status: AiNoteActionStatus::Error,
              note_id: act.note_id,
              title: act.title.unwrap_or_else(|| "Unknown note".to_string()),
              content: append_body,
              tags: Vec::new(),
              pinned: None,
              previous_note: None,
              summary: None,
              error: Some("No target note found to append to".to_string()),
            });
            continue;
          };
          if append_body.is_empty() {
            records.push(AiNoteActionRecord {
              id: action_id,
              kind: AiNoteActionKind::Append,
              status: AiNoteActionStatus::Error,
              note_id: Some(tid),
              title: act.title.unwrap_or_default(),
              content: String::new(),
              tags: Vec::new(),
              pinned: None,
              previous_note: None,
              summary: None,
              error: Some("Appended content must not be empty".to_string()),
            });
            continue;
          }
          if let Some(existing) = store.notes.iter_mut().find(|n| n.id == tid) {
            let prev = existing.clone();
            if existing.content.trim().is_empty() {
              existing.content = append_body.clone();
            } else {
              let merged = format!("{}\n\n{}", existing.content.trim_end(), append_body);
              existing.content = merged.chars().take(50_000).collect();
            }
            existing.updated_at_ms = now;
            let note_title = existing.title.clone();
            Self::sort_notes_vec(&mut store.notes);
            store_mutated = true;
            records.push(AiNoteActionRecord {
              id: action_id,
              kind: AiNoteActionKind::Append,
              status: AiNoteActionStatus::Executed,
              note_id: Some(tid),
              title: note_title,
              content: append_body,
              tags: Vec::new(),
              pinned: None,
              previous_note: Some(prev),
              summary: Some("Content automatically appended".to_string()),
              error: None,
            });
          }
        }
        AiNoteActionKind::Replace => {
          let new_content = act
            .content
            .unwrap_or_default()
            .trim_end()
            .chars()
            .take(50_000)
            .collect::<String>();
          let target = note_agent::resolve_target_note(
            &store.notes,
            act.note_id.as_deref(),
            act.title.as_deref(),
          )
          .cloned();
          let Some(existing) = target else {
            records.push(AiNoteActionRecord {
              id: action_id,
              kind: AiNoteActionKind::Replace,
              status: AiNoteActionStatus::Error,
              note_id: act.note_id,
              title: act.title.unwrap_or_else(|| "Unknown note".to_string()),
              content: new_content,
              tags: act.tags.unwrap_or_default(),
              pinned: act.pinned,
              previous_note: None,
              summary: None,
              error: Some("No target note found to rewrite".to_string()),
            });
            continue;
          };
          let new_title = act
            .title
            .map(|s| s.trim().chars().take(120).collect::<String>())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| existing.title.clone());
          let preview: String = new_content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(70)
            .collect();
          records.push(AiNoteActionRecord {
            id: action_id,
            kind: AiNoteActionKind::Replace,
            status: AiNoteActionStatus::PendingApproval,
            note_id: Some(existing.id),
            title: new_title,
            content: new_content,
            tags: act.tags.unwrap_or_default(),
            pinned: act.pinned,
            previous_note: None,
            summary: Some(if preview.is_empty() {
              "Request to rewrite the whole note (confirmation needed)".to_string()
            } else {
              format!("Rewrite request: {preview}")
            }),
            error: None,
          });
        }
        AiNoteActionKind::Delete => {
          let target = note_agent::resolve_target_note(
            &store.notes,
            act.note_id.as_deref(),
            act.title.as_deref(),
          )
          .cloned();
          let Some(existing) = target else {
            records.push(AiNoteActionRecord {
              id: action_id,
              kind: AiNoteActionKind::Delete,
              status: AiNoteActionStatus::Error,
              note_id: act.note_id,
              title: act.title.unwrap_or_else(|| "Unknown note".to_string()),
              content: String::new(),
              tags: Vec::new(),
              pinned: None,
              previous_note: None,
              summary: None,
              error: Some("No target note found to delete".to_string()),
            });
            continue;
          };
          records.push(AiNoteActionRecord {
            id: action_id,
            kind: AiNoteActionKind::Delete,
            status: AiNoteActionStatus::PendingApproval,
            note_id: Some(existing.id),
            title: existing.title,
            content: String::new(),
            tags: Vec::new(),
            pinned: None,
            previous_note: None,
            summary: Some("Request to delete the whole note (confirmation needed)".to_string()),
            error: None,
          });
        }
        AiNoteActionKind::Read => {
          let target = note_agent::resolve_target_note(
            &store.notes,
            act.note_id.as_deref(),
            act.title.as_deref(),
          )
          .cloned();
          let Some(existing) = target else {
            records.push(AiNoteActionRecord {
              id: action_id,
              kind: AiNoteActionKind::Read,
              status: AiNoteActionStatus::Error,
              note_id: act.note_id,
              title: act.title.unwrap_or_else(|| "Unknown note".to_string()),
              content: String::new(),
              tags: Vec::new(),
              pinned: None,
              previous_note: None,
              summary: None,
              error: Some("No target note found to read".to_string()),
            });
            continue;
          };
          if allow_read_followup
            && read_payloads.len() < 2
            && !read_payloads.iter().any(|(id, _, _)| id == &existing.id)
          {
            read_payloads.push((
              existing.id.clone(),
              existing.title.clone(),
              existing.content.chars().take(8000).collect(),
            ));
          }
          records.push(AiNoteActionRecord {
            id: action_id,
            kind: AiNoteActionKind::Read,
            status: AiNoteActionStatus::Executed,
            note_id: Some(existing.id),
            title: existing.title,
            content: String::new(),
            tags: Vec::new(),
            pinned: None,
            previous_note: None,
            summary: Some(if allow_read_followup {
              "Full text read and automatically sent back to the AI to continue answering".to_string()
            } else {
              "Full text read".to_string()
            }),
            error: None,
          });
        }
      }
    }

    (records, read_payloads, store_mutated)
  }

  pub(super) async fn process_ai_note_actions_for_direct(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    msg_id: &str,
    raw_reply: &str,
    orig_user_msg: &str,
    allow_read_followup: bool,
  ) -> Option<String> {
    let parsed = note_agent::parse_note_actions(raw_reply);
    if parsed.is_empty() {
      return None;
    }

    let target_id = format!("{}:{}", key.provider_id.as_str(), key.uuid);
    let (snap_opt, followup_opt) = {
      let mut locked = self.inner.lock().await;
      if !locked.store.settings.ai_note_access_enabled {
        return None;
      }
      let source_label = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .map(|a| format!("AI single chat · {}", a.alias))
        .unwrap_or_else(|| "AI single chat".to_string());
      let (records, read_payloads, store_mutated) =
        Self::apply_parsed_note_actions_locked(&mut locked.store, parsed, &source_label, allow_read_followup);
      if records.is_empty() {
        return None;
      }
      if let Some(msg) = Self::find_message_mut_locked(&mut locked.store, "direct", &target_id, msg_id) {
        msg.note_actions = records;
      }
      locked.persist_or_notify(MessageWrites::Only(msg_id));
      if store_mutated {
        self.mark_store_dirty();
      }
      let followup = if read_payloads.is_empty() {
        None
      } else {
        Some(note_agent::build_read_followup_prompt(orig_user_msg, &read_payloads))
      };
      (Some(Self::snapshot_from_locked(&locked)), followup)
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
    followup_opt
  }

  pub(super) async fn process_ai_note_actions_for_group(
    &self,
    app: &AppHandle,
    group_id: &str,
    msg_id: &str,
    raw_reply: &str,
    orig_user_msg: &str,
    allow_read_followup: bool,
  ) -> Option<String> {
    let parsed = note_agent::parse_note_actions(raw_reply);
    if parsed.is_empty() {
      return None;
    }

    let (snap_opt, followup_opt) = {
      let mut locked = self.inner.lock().await;
      if !locked.store.settings.ai_note_access_enabled {
        return None;
      }
      let source_label = locked
        .store
        .group_chats
        .iter()
        .find(|g| g.id == group_id)
        .map(|g| format!("Group chat · {}", g.name))
        .unwrap_or_else(|| "AI group chat".to_string());
      let (records, read_payloads, store_mutated) =
        Self::apply_parsed_note_actions_locked(&mut locked.store, parsed, &source_label, allow_read_followup);
      if records.is_empty() {
        return None;
      }
      if let Some(msg) = Self::find_message_mut_locked(&mut locked.store, "group", group_id, msg_id) {
        msg.note_actions = records;
      }
      locked.persist_or_notify(MessageWrites::Only(msg_id));
      if store_mutated {
        self.mark_store_dirty();
      }
      let followup = if read_payloads.is_empty() {
        None
      } else {
        Some(note_agent::build_read_followup_prompt(orig_user_msg, &read_payloads))
      };
      (Some(Self::snapshot_from_locked(&locked)), followup)
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
    followup_opt
  }

  #[allow(clippy::too_many_arguments)]
  pub(super) async fn handle_direct_reply_note_actions(
    self: &Arc<Self>,
    app: &AppHandle,
    key: &AccountKey,
    proxy_url: &Option<Url>,
    timezone: &Option<String>,
    external_agent: &Option<ExternalAgentRecord>,
    orig_content: &str,
    assistant_msg_id: &str,
    raw_reply: &str,
    allow_read_followup: bool,
  ) {
    let Some(followup_prompt) = self
      .process_ai_note_actions_for_direct(
        app,
        key,
        assistant_msg_id,
        raw_reply,
        orig_content,
        allow_read_followup,
      )
      .await
    else {
      return;
    };

    let prep = {
      let mut locked = self.inner.lock().await;
      let alias = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .map(|a| a.alias.clone())
        .or_else(|| external_agent.as_ref().map(|e| e.name.clone()))
        .unwrap_or_else(|| "Assistant".to_string());
      let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
          && c.account_uuid == key.uuid
      }) else {
        return;
      };
      let followup_id = Uuid::new_v4().hyphenated().to_string();
      let new_msg = GroupChatMessage {
        id: followup_id.clone(),
        role: "assistant".to_string(),
        sender: Some(key.clone()),
        sender_name: alias,
        content: String::new(),
        created_at_ms: now_ms(),
        status: GroupReplyStatus::Sending,
        targets: Vec::new(),
        error: None,
        stage_label: Some("Note read, continuing reply…".to_string()),
        hop_depth: 0,
        auto_routed_channel: None,
        media: Vec::new(),
        pending_approval: None,
        remote_id: None,
        note_actions: Vec::new(),
        reply_to_id: None,
        task: None,
      };
      let (bound_thread_url, last_remote_event_id) = if chat.messages.iter().any(|m| m.id == assistant_msg_id) {
        chat.messages.push(new_msg);
        (chat.thread_url.clone(), chat.last_remote_event_id.clone())
      } else if let Some(topic) = chat
        .archived_topics
        .iter_mut()
        .find(|t| t.messages.iter().any(|m| m.id == assistant_msg_id))
      {
        topic.messages.push(new_msg);
        (topic.thread_url.clone(), topic.last_remote_event_id.clone())
      } else {
        chat.messages.push(new_msg);
        (chat.thread_url.clone(), chat.last_remote_event_id.clone())
      };
      if locked.persist().is_err() {
        return;
      }
      (followup_id, bound_thread_url, last_remote_event_id, Self::snapshot_from_locked(&locked))
    };

    self.emit_snapshot(app, &prep.3);
    self.dispatch_direct_turn(
      app,
      key.clone(),
      proxy_url.clone(),
      timezone.clone(),
      external_agent.clone(),
      orig_content.to_string(),
      Vec::new(),
      prep.1,
      prep.2,
      Some(followup_prompt),
      None,
      prep.0,
      false,
    );
  }

  pub(super) fn collect_online_remote_control_hosts(locked: &InnerState) -> Vec<(String, String, String)> {
    let w = &locked.store.settings.webdav;
    if w.provider != CloudSyncProvider::SelfHosted
      || !w.auto_sync_enabled
      || w.auth_token.trim().is_empty()
      || !locked.self_hosted_sync_status.connected
      || !crate::extensions::is_remote_control_sync_allowed(&w.url)
    {
      return Vec::new();
    }
    let now = now_ms();
    let mut hosts: Vec<(String, String, String)> = locked
      .remote_hosts
      .values()
      .filter(|h| h.remote_control_enabled && now.saturating_sub(h.last_seen_ms) <= 120_000)
      .map(|h| (h.device_id.clone(), h.device_name.clone(), h.platform.clone()))
      .collect();
    hosts.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    hosts
  }

  pub(super) fn resolve_remote_host_target(
    target: Option<&str>,
    hosts: &[(String, String, String)],
    prefer_remote_when_none: bool,
  ) -> Option<(String, String)> {
    if hosts.is_empty() {
      return None;
    }
    let Some(raw) = target.map(str::trim).filter(|s| !s.is_empty()) else {
      return if prefer_remote_when_none {
        hosts.first().map(|h| (h.0.clone(), h.1.clone()))
      } else {
        None
      };
    };
    let low = raw.to_ascii_lowercase();
    if cfg!(desktop) && !prefer_remote_when_none && (low == "local" || raw == "本机") {
      return None;
    }
    if let Some(h) = hosts.iter().find(|h| h.0.eq_ignore_ascii_case(raw)) {
      return Some((h.0.clone(), h.1.clone()));
    }
    if let Some(h) = hosts
      .iter()
      .find(|h| h.1.to_ascii_lowercase().contains(&low) || low.contains(&h.1.to_ascii_lowercase()))
    {
      return Some((h.0.clone(), h.1.clone()));
    }
    let wanted_plat = if low.contains("mac") || low.contains("apple") || low.contains("darwin") {
      Some("mac")
    } else if low.contains("win") {
      Some("win")
    } else if low.contains("linux") {
      Some("linux")
    } else {
      None
    };
    if let Some(p) = wanted_plat {
      if cfg!(desktop) && !prefer_remote_when_none {
        let local_plat = crate::platform::current_platform_name().to_ascii_lowercase();
        if local_plat.contains(p) {
          return None;
        }
      }
      if let Some(h) = hosts
        .iter()
        .find(|h| h.2.to_ascii_lowercase().contains(p))
      {
        return Some((h.0.clone(), h.1.clone()));
      }
    }
    None
  }

  pub(super) fn build_context_desktop_prompt(locked: &InnerState) -> Option<String> {
    let local_os = if cfg!(desktop) && locked.store.settings.computer_use.enabled {
      Some(if cfg!(target_os = "macos") {
        "macOS"
      } else if cfg!(target_os = "windows") {
        "Windows"
      } else {
        "Linux"
      })
    } else {
      None
    };
    let remote_hosts = Self::collect_online_remote_control_hosts(locked);
    if local_os.is_none() && remote_hosts.is_empty() {
      return None;
    }
    Some(crate::desktop_tools::build_desktop_control_prompt_with_hosts(
      local_os,
      &remote_hosts,
    ))
  }

  #[cfg(desktop)]
  pub(super) fn cache_desktop_outbound_media(
    app_data_dir: &Path,
    abs_path: &str,
    custom_name: Option<&str>,
  ) -> Option<GroupMediaAttachment> {
    use base64::Engine as _;
    const MAX_BYTES: usize = 50 * 1024 * 1024;
    let path = std::path::Path::new(abs_path);
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
      return None;
    }
    let file_name = custom_name
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(str::to_string)
      .or_else(|| path.file_name().map(|s| s.to_string_lossy().to_string()))
      .unwrap_or_else(|| "file.bin".to_string());
    let kind = crate::protocol_client::classify_media_kind("", None, Some(&file_name));
    let ext = Self::safe_media_cache_ext(None, Some(&file_name), "");
    let cache_dir = app_data_dir.join("media_cache");
    let _ = std::fs::create_dir_all(&cache_dir);
    let cache_name = format!("{}.{}", Uuid::new_v4().simple(), ext);
    std::fs::write(cache_dir.join(&cache_name), &bytes).ok()?;
    let resolved_mime = Self::mime_from_cache_filename(&cache_name).to_string();
    let text_preview = Self::extract_utf8_text_preview(&bytes, Some(&resolved_mime), Some(&file_name), "");
    let inline_url = if kind == "image" && bytes.len() <= 256 * 1024 {
      format!(
        "data:{};base64,{}",
        resolved_mime,
        base64::engine::general_purpose::STANDARD.encode(&bytes)
      )
    } else {
      String::new()
    };
    Some(GroupMediaAttachment {
      kind: kind.to_string(),
      url: inline_url,
      mime_type: Some(resolved_mime),
      name: Some(file_name),
      local_path: Some(cache_name),
      text_preview,
      size_bytes: Some(bytes.len() as u64),
      sync_blob_sha256: None,
    })
  }

  #[allow(clippy::too_many_arguments)]
  pub(super) async fn append_outbound_media_to_chat_message(
    self: &Arc<Self>,
    app: &AppHandle,
    is_group: bool,
    group_id: &str,
    member_pid: &ProviderId,
    member_uuid: &str,
    msg_id: &str,
    extra_media: Vec<GroupMediaAttachment>,
  ) {
    if extra_media.is_empty() {
      return;
    }
    let push_info = {
      let mut locked = self.inner.lock().await;
      let mut sync_payload: Option<(
        String,
        &'static str,
        String,
        crate::self_hosted_sync::SyncEventPayload,
      )> = None;
      let mut updated = false;
      if is_group {
        if let Some(g) = locked.store.group_chats.iter_mut().find(|g| g.id == group_id) {
          if let Some(m) = g.messages.iter_mut().find(|m| m.id == msg_id) {
            m.media.extend(extra_media);
            updated = true;
            sync_payload = Some((
              group_id.to_string(),
              "group_message_upsert",
              format!("{group_id}:{msg_id}"),
              crate::self_hosted_sync::SyncEventPayload::GroupMessageUpsert {
                group_id: group_id.to_string(),
                message: Self::sanitize_sync_message_for_event(m),
              },
            ));
          }
        }
      } else if let Some(c) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == member_pid
          && c.account_uuid == member_uuid
      }) {
        let thread_url = c.thread_url.clone();
        if let Some(m) = c.messages.iter_mut().find(|m| m.id == msg_id) {
          m.media.extend(extra_media);
          updated = true;
          sync_payload = Some((
            String::new(),
            "direct_message_upsert",
            format!("{}:{}:{}", member_pid.as_str(), member_uuid, msg_id),
            crate::self_hosted_sync::SyncEventPayload::DirectMessageUpsert {
              provider_id: member_pid.clone(),
              account_uuid: member_uuid.to_string(),
              thread_url,
              message: Self::sanitize_sync_message_for_event(m),
            },
          ));
        }
      }
      if !updated {
        return;
      }
      locked.persist_or_notify(MessageWrites::Only(msg_id));
      let snap = Self::snapshot_from_locked(&locked);
      if let Some((_, kind, entity_id, payload)) = sync_payload {
        Self::spawn_self_hosted_event_push_with_media(
          app,
          &locked.store.settings.webdav,
          &self.self_hosted_rt,
          Some(locked.app_data_dir.clone()),
          kind,
          entity_id,
          payload,
        );
      }
      self.mark_store_dirty();
      snap
    };
    self.emit_snapshot(app, &push_info);
  }

  pub(super) async fn append_group_desktop_followup_message(
    &self,
    app: &AppHandle,
    group_id: &str,
    parent_msg_id: &str,
    member_key: &AccountKey,
    hop_depth: u8,
    stage_text: &str,
  ) -> Option<String> {
    let (fid, snap) = {
      let mut locked = self.inner.lock().await;
      let g_idx = locked.store.group_chats.iter().position(|g| g.id == group_id)?;
      let alias = Self::resolve_member_alias_locked(&locked, member_key)
        .unwrap_or_else(|| member_key.uuid.chars().take(6).collect());
      let messages = &mut locked.store.group_chats[g_idx].messages;
      if !messages.iter().any(|message| message.id == parent_msg_id) {
        return None;
      }
      let fid = Uuid::new_v4().hyphenated().to_string();
      messages.push(GroupChatMessage {
        id: fid.clone(),
        role: "assistant".to_string(),
        sender: Some(member_key.clone()),
        sender_name: alias,
        content: String::new(),
        created_at_ms: now_ms(),
        status: GroupReplyStatus::Queued,
        targets: Vec::new(),
        error: None,
        stage_label: Some(stage_text.to_string()),
        hop_depth,
        auto_routed_channel: None,
        media: Vec::new(),
        pending_approval: None,
        remote_id: None,
        note_actions: Vec::new(),
        reply_to_id: Some(parent_msg_id.to_string()),
        task: None,
      });
      if locked.persist().is_err() {
        locked.store.group_chats[g_idx].messages.pop();
        return None;
      }
      (fid, Self::snapshot_from_locked(&locked))
    };
    self.emit_snapshot(app, &snap);
    Some(fid)
  }

  fn is_catastrophic_desktop_command(tool: &str, args: &serde_json::Value) -> bool {
    let tool_low = tool.trim().to_ascii_lowercase();
    if tool_low != "desktop_shell" && tool_low != "shell" && tool_low != "exec" && tool_low != "run_command" {
      return false;
    }
    let cmd = args
      .get("command")
      .or_else(|| args.get("cmd"))
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .to_ascii_lowercase();
    if cmd.trim().is_empty() {
      return false;
    }
    let normalized = cmd.split_whitespace().collect::<Vec<_>>().join(" ");
    normalized.contains("rm -rf /")
      || normalized.contains("rm -fr /")
      || normalized.contains("mkfs.")
      || normalized.contains("diskutil erasedisk")
      || normalized.contains("format-volume")
      || normalized.contains("shutdown ")
      || normalized == "shutdown"
      || normalized == "reboot"
      || normalized.starts_with("reboot ")
      || normalized.contains(":(){ :|:& };:")
  }

  pub(super) async fn execute_chat_desktop_action_blocks(
    self: &Arc<Self>,
    app: &AppHandle,
    chat_key: &str,
    target_name: &str,
    raw_reply: &str,
    is_group: bool,
    target_id: &str,
    member_pid: &ProviderId,
    member_uuid: &str,
    msg_id: &str,
  ) -> Option<(String, Vec<crate::protocol_client::DirectUploadAttachment>, bool)> {
    use base64::Engine as _;
    use crate::desktop_tools::{
      classify_tool_risk, execute_desktop_tool, get_chat_desktop_session_allows,
      is_emergency_stopped, next_chat_desktop_step, parse_desktop_action_blocks,
      register_approval_waiter, set_chat_desktop_session_allow, summarize_tool_call,
      DesktopControlProgress, DesktopToolRisk,
    };
    use crate::storage::{ComputerUseApprovalMode, DirectApprovalOption};

    let actions = parse_desktop_action_blocks(raw_reply);
    if actions.is_empty() {
      return None;
    }
    #[allow(unused_variables)]
    let (cu_settings, remote_hosts, webdav_cfg, app_data_dir, local_dev_id) = {
      let locked = self.inner.lock().await;
      (
        locked.store.settings.computer_use.clone(),
        Self::collect_online_remote_control_hosts(&locked),
        locked.store.settings.webdav.clone(),
        locked.app_data_dir.clone(),
        locked.store.settings.webdav.sync_device_id.clone(),
      )
    };
    let local_enabled = cfg!(desktop) && cu_settings.enabled;
    if is_emergency_stopped() {
      return None;
    }
    if !local_enabled && remote_hosts.is_empty() {
      let hint = "Computer control command detected, but the Computer control switch is not enabled yet (enable it under Built-in brain → Computer control)".to_string();
      let snap_opt = {
        let mut locked = self.inner.lock().await;
        let mut changed = false;
        if is_group {
          if let Some(g) = locked.store.group_chats.iter_mut().find(|g| g.id == target_id) {
            if let Some(m) = g.messages.iter_mut().find(|m| m.id == msg_id) {
              m.stage_label = Some(hint);
              changed = true;
            }
          }
        } else if let Some(c) = locked.store.cue_direct_chats.iter_mut().find(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == member_pid
            && c.account_uuid == member_uuid
        }) {
          if let Some(m) = c.messages.iter_mut().find(|m| m.id == msg_id) {
            m.stage_label = Some(hint);
            changed = true;
          } else {
            for t in &mut c.archived_topics {
              if let Some(m) = t.messages.iter_mut().find(|m| m.id == msg_id) {
                m.stage_label = Some(hint);
                changed = true;
                break;
              }
            }
          }
        }
        if changed {
          let _ = locked.persist_metadata();
          Some(Self::snapshot_from_locked(&locked))
        } else {
          None
        }
      };
      if let Some(snap) = snap_opt {
        self.emit_snapshot(app, &snap);
      }
      return None;
    }

    let max_steps = cu_settings.max_steps.min(100);
    let mut result_blocks: Vec<String> = Vec::new();
    let mut screenshot_atts: Vec<crate::protocol_client::DirectUploadAttachment> = Vec::new();
    let mut collected_outbound_media: Vec<GroupMediaAttachment> = Vec::new();
    let mut aborted = false;

    for act in actions {
      if is_emergency_stopped() {
        result_blocks.push("[Emergency stop triggered; the desktop control task was aborted]".to_string());
        aborted = true;
        break;
      }
      let Some(step) = next_chat_desktop_step(chat_key, max_steps) else {
        result_blocks.push(format!("[Reached the maximum control steps ({max_steps} steps); stopping further actions]"));
        aborted = true;
        break;
      };

      let risk = classify_tool_risk(&act.tool, &act.args);
      let summary = summarize_tool_call(&act.tool, &act.args);
      let (allow_gui, allow_high_risk) = get_chat_desktop_session_allows(chat_key);
      let global_auto = self.auto_approve.load(Ordering::SeqCst)
        && !Self::is_catastrophic_desktop_command(&act.tool, &act.args);
      let need_approval = if global_auto {
        false
      } else {
        match (cu_settings.approval_mode, risk) {
          (_, DesktopToolRisk::ReadOnly) => false,
          (ComputerUseApprovalMode::AutoAll, _) => false,
          (ComputerUseApprovalMode::AutoGuiAskShell, DesktopToolRisk::Gui) => false,
          (ComputerUseApprovalMode::AutoGuiAskShell, DesktopToolRisk::HighRisk) => !allow_high_risk,
          (ComputerUseApprovalMode::AlwaysAsk, DesktopToolRisk::Gui) => !allow_gui,
          (ComputerUseApprovalMode::AlwaysAsk, DesktopToolRisk::HighRisk) => !allow_high_risk,
        }
      };

      let _ = app.emit(
        "desktop-control-progress",
        DesktopControlProgress {
          active: true,
          step,
          max_steps,
          action: if need_approval {
            format!("Waiting for confirmation: {summary}")
          } else {
            summary.clone()
          },
          target_name: target_name.to_string(),
        },
      );

      let mut approved = true;
      if need_approval {
        let approval_id = Uuid::new_v4().hyphenated().to_string();
        let req = DirectApprovalRequest {
          provider: "desktop".to_string(),
          approval_id: approval_id.clone(),
          conversation_id: None,
          dispatch_id: None,
          display_hint: Some("Computer control authorization".to_string()),
          message_revision: None,
          allow_always_scope: None,
          input_mode: None,
          input_placeholder: None,
          summary: if max_steps == 0 {
            format!("Step {step} ({target_name}): {summary}")
          } else {
            format!("Step {step}/{max_steps} ({target_name}): {summary}")
          },
          options: vec![
            DirectApprovalOption {
              label: "Allow once".to_string(),
              decision: "allow_once".to_string(),
              destructive: false,
            },
            DirectApprovalOption {
              label: "Allow similar this round".to_string(),
              decision: "allow_session".to_string(),
              destructive: false,
            },
            DirectApprovalOption {
              label: "Reject".to_string(),
              decision: "deny".to_string(),
              destructive: true,
            },
          ],
        };
        let rx = register_approval_waiter(approval_id.clone());
        let state_saved = if is_group {
          self
            .update_group_message_approval_state(
              app,
              target_id,
              msg_id,
              GroupReplyStatus::WaitingApproval,
              None,
              Some(None),
              Some(Some(req)),
              true,
            )
            .await
        } else {
          self
            .update_direct_reply(
              app,
              member_pid,
              member_uuid,
              msg_id,
              GroupReplyStatus::WaitingApproval,
              None,
              Some(None),
              None,
              None,
              Some(Some(req)),
              true,
            )
            .await;
          true
        };
        if !state_saved {
          crate::desktop_tools::resolve_pending_desktop_approval(&approval_id, "deny");
          result_blocks.push("[Task stopped manually; desktop control wait cancelled]".to_string());
          aborted = true;
          break;
        }
        let decision = match tokio::time::timeout(std::time::Duration::from_secs(300), rx).await {
          Ok(Ok(d)) => d,
          _ => {
            crate::desktop_tools::resolve_pending_desktop_approval(&approval_id, "deny");
            "deny".to_string()
          }
        };
        if is_group {
          let ok = self
            .update_group_message_approval_state(
              app,
              target_id,
              msg_id,
              GroupReplyStatus::Done,
              None,
              Some(None),
              Some(None),
              true,
            )
            .await;
          if !ok {
            aborted = true;
            break;
          }
        } else {
          self
            .update_direct_reply(
              app,
              member_pid,
              member_uuid,
              msg_id,
              GroupReplyStatus::Done,
              None,
              Some(None),
              None,
              None,
              Some(None),
              true,
            )
            .await;
        }
        match decision.as_str() {
          "allow_once" => approved = true,
          "allow_session" => {
            approved = true;
            set_chat_desktop_session_allow(chat_key, risk == DesktopToolRisk::HighRisk);
          }
          _ => approved = false,
        }
      }

      if is_emergency_stopped() {
        result_blocks.push("[Emergency stop triggered; the desktop control task was aborted]".to_string());
        aborted = true;
        break;
      }

      if !approved {
        result_blocks.push(format!("[Tool {}] User rejected execution ({summary})", act.tool));
        continue;
      }

      let _ = app.emit(
        "desktop-control-progress",
        DesktopControlProgress {
          active: true,
          step,
          max_steps,
          action: summary.clone(),
          target_name: target_name.to_string(),
        },
      );

      let remote_dest =
        Self::resolve_remote_host_target(act.target.as_deref(), &remote_hosts, !local_enabled);
      if remote_dest.is_none() && !local_enabled {
        result_blocks.push(format!(
          "[Tool {}] No matching online remote computer found (available devices: {})",
          act.tool,
          remote_hosts
            .iter()
            .map(|h| format!("{}({})", h.1, h.2))
            .collect::<Vec<_>>()
            .join("、")
        ));
        continue;
      }

      match remote_dest {
        Some((target_dev_id, target_dev_name)) => {
          if let Err(err) =
            crate::extensions::verify_remote_control_sync_access(app, &webdav_cfg.url).await
          {
            result_blocks.push(format!("[Tool {}] {err}", act.tool));
            continue;
          }
          if local_dev_id.is_empty() {
            result_blocks.push(format!("[Tool {}] Local sync device identifier is not initialized", act.tool));
            continue;
          }
          let call_id = Uuid::new_v4().hyphenated().to_string();
          let (tx, rx) = tokio::sync::oneshot::channel();
          if let Ok(mut map) = self.remote_tool_waiters.lock() {
            map.insert(call_id.clone(), tx);
          }
          Self::spawn_self_hosted_event_push(
            app,
            &webdav_cfg,
            &self.self_hosted_rt,
            "remote_tool_call",
            call_id.clone(),
            crate::self_hosted_sync::SyncEventPayload::RemoteToolCall {
              call_id: call_id.clone(),
              target_device_id: target_dev_id,
              source_device_id: local_dev_id.clone(),
              tool: act.tool.clone(),
              args: act.args.clone(),
              caller_name: target_name.to_string(),
              approved_by_user: true,
            },
          );
          let wait_res = tokio::time::timeout(std::time::Duration::from_secs(120), rx).await;
          if let Ok(mut map) = self.remote_tool_waiters.lock() {
            map.remove(&call_id);
          }
          match wait_res {
            Ok(Ok(remote_out)) => {
              let clipped: String = remote_out.text.chars().take(6000).collect();
              if remote_out.ok {
                result_blocks.push(format!(
                  "[Remote:{target_dev_name} · {} · {summary}]\n{clipped}",
                  act.tool
                ));
              } else {
                result_blocks.push(format!(
                  "[Remote:{target_dev_name} · {} execution failed · {summary}]\n{clipped}",
                  act.tool
                ));
              }
              if let Some(b64) = remote_out.screenshot_jpeg_b64 {
                let size = base64::engine::general_purpose::STANDARD
                  .decode(b64.trim())
                  .map(|b| b.len())
                  .unwrap_or(0);
                screenshot_atts.push(crate::protocol_client::DirectUploadAttachment {
                  name: format!("desktop_step_{step}.jpg"),
                  mime_type: "image/jpeg".to_string(),
                  data_base64: b64,
                  size,
                  local_path: None,
                  extracted_text: None,
                });
              }
              if let Some(sha) = remote_out.outbound_file_blob_sha256 {
                let fname = remote_out
                  .outbound_file_name
                  .unwrap_or_else(|| "file.bin".to_string());
                let kind = crate::protocol_client::classify_media_kind(
                  "",
                  remote_out.outbound_file_mime.as_deref(),
                  Some(&fname),
                );
                collected_outbound_media.push(GroupMediaAttachment {
                  kind: kind.to_string(),
                  url: String::new(),
                  mime_type: remote_out.outbound_file_mime,
                  name: Some(fname),
                  local_path: None,
                  text_preview: None,
                  size_bytes: remote_out.outbound_file_size_bytes,
                  sync_blob_sha256: Some(sha),
                });
              }
            }
            Ok(Err(_)) => {
              result_blocks.push(format!("[Remote:{target_dev_name} · {}] Remote response channel closed", act.tool));
            }
            Err(_) => {
              result_blocks.push(format!(
                "[Remote:{target_dev_name} · {}] Timed out waiting for the remote computer (120 seconds)",
                act.tool
              ));
            }
          }
        }
        None => match execute_desktop_tool(&act.tool, &act.args, &cu_settings).await {
          Ok(out) => {
            let clipped: String = out.text.chars().take(6000).collect();
            result_blocks.push(format!("[Tool {} · {summary}]\n{clipped}", act.tool));
            if let Some(b64) = out.screenshot_jpeg_b64 {
              let size = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map(|b| b.len())
                .unwrap_or(0);
              screenshot_atts.push(crate::protocol_client::DirectUploadAttachment {
                name: format!("desktop_step_{step}.jpg"),
                mime_type: "image/jpeg".to_string(),
                data_base64: b64,
                size,
                local_path: None,
                extracted_text: None,
              });
            }
            #[cfg(desktop)]
            if let Some((abs_path, custom_name)) = out.outbound_file {
              if let Some(att) = Self::cache_desktop_outbound_media(
                &app_data_dir,
                &abs_path,
                custom_name.as_deref(),
              ) {
                collected_outbound_media.push(att);
              }
            }
          }
          Err(err) => {
            result_blocks.push(format!("[Tool {} execution failed · {summary}]\n{err}", act.tool));
          }
        },
      }
    }

    if !collected_outbound_media.is_empty() {
      self
        .append_outbound_media_to_chat_message(
          app,
          is_group,
          target_id,
          member_pid,
          member_uuid,
          msg_id,
          collected_outbound_media,
        )
        .await;
    }

    let _ = app.emit(
      "desktop-control-progress",
      DesktopControlProgress {
        active: false,
        step: 0,
        max_steps: 0,
        action: String::new(),
        target_name: String::new(),
      },
    );

    if result_blocks.is_empty() {
      return None;
    }

    let summary_text = result_blocks.join("\n\n");
    let mut trace = format!("[本机桌面控制执行结果]\n{summary_text}");
    if !screenshot_atts.is_empty() {
      trace.push_str(&format!("\n\n({} latest screenshots attached; please continue with the screenshots)", screenshot_atts.len()));
    }
    if !aborted {
      trace.push_str("\n\nPlease continue with the next action based on the results above (output a ```diehao-desktop code block), or if the task is complete, report the result to the user directly (do not output another code block).");
    }
    Some((trace, screenshot_atts, aborted))
  }

  #[allow(clippy::too_many_arguments)]
  pub(super) async fn handle_direct_reply_desktop_actions(
    self: &Arc<Self>,
    app: &AppHandle,
    key: &AccountKey,
    proxy_url: &Option<Url>,
    timezone: &Option<String>,
    orig_content: &str,
    assistant_msg_id: &str,
    raw_reply: &str,
  ) {
    let target_name = {
      let locked = self.inner.lock().await;
      locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .map(|a| a.alias.clone())
        .or_else(|| {
          locked
            .store
            .external_agents
            .iter()
            .find(|e| key.provider_id.is_external() && e.id == key.uuid)
            .map(|e| e.name.clone())
        })
        .unwrap_or_else(|| {
          if crate::storage::is_local_brain_channel_key(&key) {
            if cfg!(mobile) {
              "本机内置大脑".to_string()
            } else {
              "内置大脑".to_string()
            }
          } else {
            "Assistant".to_string()
          }
        })
    };
    let chat_key = format!("direct:{}:{}", key.provider_id.as_str(), key.uuid);
    let Some((followup_prompt, followup_atts, aborted)) = self
      .execute_chat_desktop_action_blocks(
        app,
        &chat_key,
        &target_name,
        raw_reply,
        false,
        "",
        &key.provider_id,
        &key.uuid,
        assistant_msg_id,
      )
      .await
    else {
      return;
    };

    if aborted {
      let combined = format!("{raw_reply}\n\n---\n{followup_prompt}");
      self
        .update_direct_reply(
          app,
          &key.provider_id,
          &key.uuid,
          assistant_msg_id,
          GroupReplyStatus::Done,
          Some(combined),
          Some(None),
          None,
          None,
          Some(None),
          true,
        )
        .await;
      return;
    }

    let prep = {
      let mut locked = self.inner.lock().await;
      let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
          && c.account_uuid == key.uuid
      }) else {
        return;
      };
      let followup_id = Uuid::new_v4().hyphenated().to_string();
      let new_msg = GroupChatMessage {
        id: followup_id.clone(),
        role: "assistant".to_string(),
        sender: Some(key.clone()),
        sender_name: target_name,
        content: String::new(),
        created_at_ms: now_ms(),
        status: GroupReplyStatus::Sending,
        targets: Vec::new(),
        error: None,
        stage_label: Some("Desktop action executed, waiting to continue…".to_string()),
        hop_depth: 0,
        auto_routed_channel: None,
        media: Vec::new(),
        pending_approval: None,
        remote_id: None,
        note_actions: Vec::new(),
        reply_to_id: None,
        task: None,
      };
      let keep_ctx_history = key.provider_id.is_muse() || crate::storage::is_local_brain_channel_key(&key);
      let (bound_thread_url, last_remote_event_id, muse_ctx_msgs) =
        if chat.messages.iter().any(|m| m.id == assistant_msg_id) {
          let ctx_msgs = if keep_ctx_history {
            chat.messages.clone()
          } else {
            Vec::new()
          };
          chat.messages.push(new_msg);
          (chat.thread_url.clone(), chat.last_remote_event_id.clone(), ctx_msgs)
        } else if let Some(topic) = chat
          .archived_topics
          .iter_mut()
          .find(|t| t.messages.iter().any(|m| m.id == assistant_msg_id))
        {
          let ctx_msgs = if keep_ctx_history {
            topic.messages.clone()
          } else {
            Vec::new()
          };
          topic.messages.push(new_msg);
          (topic.thread_url.clone(), topic.last_remote_event_id.clone(), ctx_msgs)
        } else {
          let ctx_msgs = if keep_ctx_history {
            chat.messages.clone()
          } else {
            Vec::new()
          };
          chat.messages.push(new_msg);
          (chat.thread_url.clone(), chat.last_remote_event_id.clone(), ctx_msgs)
        };
      if locked.persist().is_err() {
        return;
      }
      (followup_id, bound_thread_url, last_remote_event_id, muse_ctx_msgs, Self::snapshot_from_locked(&locked))
    };

    self.emit_snapshot(app, &prep.4);
    let cu_prefix = {
      let locked = self.inner.lock().await;
      Self::build_context_desktop_prompt(&locked).unwrap_or_default()
    };
    let effective_followup = if key.provider_id.is_muse() || crate::storage::is_local_brain_channel_key(&key) {
      Self::build_muse_direct_prompt(&prep.3, &followup_prompt).unwrap_or(followup_prompt)
    } else {
      followup_prompt
    };
    let full_followup = if cu_prefix.is_empty() || effective_followup.contains(&cu_prefix) {
      effective_followup
    } else {
      format!("{cu_prefix}\n\n{effective_followup}")
    };
    if key.provider_id.is_dot() {
      self.cancel_dot_watchers_for_account(&key.uuid);
    }
    self.dispatch_direct_turn(
      app,
      key.clone(),
      proxy_url.clone(),
      timezone.clone(),
      None,
      orig_content.to_string(),
      followup_atts,
      prep.1,
      prep.2,
      Some(full_followup),
      None,
      prep.0,
      false,
    );
  }

  #[cfg(desktop)]
  pub(super) async fn sync_desktop_webview_bridge_to_open_views(
    self: &Arc<Self>,
    app: &AppHandle,
  ) {
    let (local_enabled, remote_hosts) = {
      let locked = self.inner.lock().await;
      (
        locked.store.settings.computer_use.enabled,
        Self::collect_online_remote_control_hosts(&locked),
      )
    };
    let os_label = if cfg!(target_os = "macos") {
      "macOS"
    } else if cfg!(target_os = "windows") {
      "Windows"
    } else {
      "Linux"
    };
    let local_os = if local_enabled { Some(os_label) } else { None };
    let mut host_items: Vec<serde_json::Value> = Vec::new();
    if let Some(os) = local_os {
      host_items.push(serde_json::json!({ "id": "__local__", "name": "This computer", "platform": os }));
    }
    for (id, name, plat) in &remote_hosts {
      host_items.push(serde_json::json!({ "id": id, "name": name, "platform": plat }));
    }
    let hosts_json = serde_json::to_string(&host_items).unwrap_or_else(|_| "[]".to_string());
    let hint = crate::desktop_tools::build_desktop_control_prompt_with_hosts(local_os, &remote_hosts);
    let hint_json = serde_json::to_string(&hint).unwrap_or_else(|_| "\"\"".to_string());
    let script = format!(
      "(() => {{ try {{ if (typeof window.__diehaoUpdateHosts === 'function') window.__diehaoUpdateHosts({hosts_json}, {hint_json}); }} catch (_) {{}} }})();"
    );
    for (label, wv) in app.webviews() {
      if label == "manager" {
        continue;
      }
      let _ = wv.eval(&script);
    }
  }

  #[cfg(desktop)]
  pub(super) async fn handle_desktop_webview_action(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    webview_label: String,
    request_id: String,
    raw_json: String,
    approved_by_user: bool,
  ) {
    use crate::desktop_tools::{
      classify_tool_risk, execute_desktop_tool, is_emergency_stopped,
      parse_desktop_action_json, summarize_tool_call, DesktopControlProgress, DesktopToolRisk,
    };
    use crate::storage::ComputerUseApprovalMode;

    let actions = parse_desktop_action_json(&raw_json);
    let mut needs_approval = false;
    let (res_ok, host_label, summary_text) = if actions.is_empty() {
      (false, "This computer".to_string(), "No valid diehao-desktop command parsed".to_string())
    } else if is_emergency_stopped() {
      (false, "This computer".to_string(), "Emergency stop triggered; the desktop control task was aborted".to_string())
    } else {
      let (cu_settings, remote_hosts, webdav_cfg, local_dev_id, caller_name) = {
        let locked = self.inner.lock().await;
        let caller = Self::resolve_member_alias_locked(&locked, &key)
          .unwrap_or_else(|| "Web assistant".to_string());
        (
          locked.store.settings.computer_use.clone(),
          Self::collect_online_remote_control_hosts(&locked),
          locked.store.settings.webdav.clone(),
          locked.store.settings.webdav.sync_device_id.clone(),
          caller,
        )
      };

      if !cu_settings.enabled && remote_hosts.is_empty() {
        (
          false,
          "This computer".to_string(),
          "The Computer control switch is not enabled yet (enable it under Built-in brain → Computer control)".to_string(),
        )
      } else {
        let global_auto_enabled = self.auto_approve.load(Ordering::SeqCst);
        let mut need_confirm_labels: Vec<String> = Vec::new();
        for act in &actions {
          let risk = classify_tool_risk(&act.tool, &act.args);
          let auto_pass = global_auto_enabled
            && !Self::is_catastrophic_desktop_command(&act.tool, &act.args);
          let must_ask = !approved_by_user
            && !auto_pass
            && match (cu_settings.approval_mode, risk) {
              (_, DesktopToolRisk::ReadOnly) => false,
              (ComputerUseApprovalMode::AutoAll, _) => false,
              (ComputerUseApprovalMode::AutoGuiAskShell, DesktopToolRisk::Gui) => false,
              (ComputerUseApprovalMode::AutoGuiAskShell, DesktopToolRisk::HighRisk) => true,
              (ComputerUseApprovalMode::AlwaysAsk, DesktopToolRisk::Gui) => true,
              (ComputerUseApprovalMode::AlwaysAsk, DesktopToolRisk::HighRisk) => true,
            };
          if must_ask {
            need_confirm_labels.push(summarize_tool_call(&act.tool, &act.args));
          }
        }
        if !need_confirm_labels.is_empty() {
          needs_approval = true;
          (
            false,
            "This computer".to_string(),
            format!("User confirmation via Allow execution is needed: {}", need_confirm_labels.join("；")),
          )
        } else {
          let mut parts = Vec::new();
          let mut all_ok = true;
          let mut last_host = "This computer".to_string();
          let max_steps = cu_settings.max_steps.min(100);
          for (idx, act) in actions.iter().enumerate() {
            let summary = summarize_tool_call(&act.tool, &act.args);
            let _ = app.emit(
              "desktop-control-progress",
              DesktopControlProgress {
                active: true,
                step: (idx as u8) + 1,
                max_steps,
                action: summary.clone(),
                target_name: caller_name.clone(),
              },
            );
            let target_clean = act.target.as_deref().map(str::trim).unwrap_or("");
            let remote_dest = if target_clean.is_empty() || target_clean == "__local__" {
              None
            } else {
              Self::resolve_remote_host_target(Some(target_clean), &remote_hosts, !cu_settings.enabled)
            };
            match remote_dest {
              Some((target_dev_id, target_dev_name)) => {
                last_host = target_dev_name.clone();
                if let Err(err) =
                  crate::extensions::verify_remote_control_sync_access(app, &webdav_cfg.url).await
                {
                  all_ok = false;
                  parts.push(format!("[Tool {}] {err}", act.tool));
                  continue;
                }
                if local_dev_id.is_empty() {
                  all_ok = false;
                  parts.push(format!("[Tool {}] Local sync device identifier is not initialized", act.tool));
                  continue;
                }
                let call_id = Uuid::new_v4().hyphenated().to_string();
                let (tx, rx) = tokio::sync::oneshot::channel();
                if let Ok(mut map) = self.remote_tool_waiters.lock() {
                  map.insert(call_id.clone(), tx);
                }
                Self::spawn_self_hosted_event_push(
                  app,
                  &webdav_cfg,
                  &self.self_hosted_rt,
                  "remote_tool_call",
                  call_id.clone(),
                  crate::self_hosted_sync::SyncEventPayload::RemoteToolCall {
                    call_id: call_id.clone(),
                    target_device_id: target_dev_id,
                    source_device_id: local_dev_id.clone(),
                    tool: act.tool.clone(),
                    args: act.args.clone(),
                    caller_name: caller_name.clone(),
                    approved_by_user: true,
                  },
                );
                let wait_res = tokio::time::timeout(std::time::Duration::from_secs(120), rx).await;
                if let Ok(mut map) = self.remote_tool_waiters.lock() {
                  map.remove(&call_id);
                }
                match wait_res {
                  Ok(Ok(remote_out)) => {
                    let clipped: String = remote_out.text.chars().take(6000).collect();
                    if remote_out.ok {
                      parts.push(format!("[Remote:{target_dev_name} · {} · {summary}]\n{clipped}", act.tool));
                    } else {
                      all_ok = false;
                      parts.push(format!("[Remote:{target_dev_name} · {} failed · {summary}]\n{clipped}", act.tool));
                    }
                  }
                  Ok(Err(_)) => {
                    all_ok = false;
                    parts.push(format!("[Remote:{target_dev_name} · {}] Remote response channel closed", act.tool));
                  }
                  Err(_) => {
                    all_ok = false;
                    parts.push(format!("[Remote:{target_dev_name} · {}] Execution timed out (120 seconds)", act.tool));
                  }
                }
              }
              None => {
                if !cu_settings.enabled {
                  all_ok = false;
                  parts.push(format!("[Tool {}] Allow AI to control this computer is not enabled on this computer", act.tool));
                  continue;
                }
                last_host = "This computer".to_string();
                match execute_desktop_tool(&act.tool, &act.args, &cu_settings).await {
                  Ok(out) => {
                    let clipped: String = out.text.chars().take(6000).collect();
                    parts.push(format!("[Tool {} · {summary}]\n{clipped}", act.tool));
                  }
                  Err(err) => {
                    all_ok = false;
                    parts.push(format!("[Tool {} execution failed · {summary}]\n{err}", act.tool));
                  }
                }
              }
            }
          }
          let _ = app.emit(
            "desktop-control-progress",
            DesktopControlProgress {
              active: false,
              step: 0,
              max_steps: 0,
              action: String::new(),
              target_name: String::new(),
            },
          );
          let body = parts.join("\n\n");
          let summary = format!(
            "[本机桌面控制执行结果]\n{body}\n\nPlease continue with the next action based on the results above (output a ```diehao-desktop code block), or if the task is complete, report the result to the user directly (do not output another code block)."
          );
          (all_ok, last_host, summary)
        }
      }
    };

    if let Some(wv) = app.get_webview(&webview_label) {
      let req_json = serde_json::to_string(&request_id).unwrap_or_else(|_| "\"\"".to_string());
      let res_json = serde_json::json!({
        "ok": res_ok,
        "needsApproval": needs_approval,
        "hostName": host_label,
        "summaryText": summary_text,
      })
      .to_string();
      let script = format!(
        "(() => {{ try {{ if (typeof window.__diehaoOnDesktopResult === 'function') window.__diehaoOnDesktopResult({req_json}, {res_json}); }} catch (_) {{}} }})();"
      );
      let _ = wv.eval(&script);
    }
  }

  pub(super) async fn process_desktop_actions_for_group(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    msg_id: &str,
    raw_reply: &str,
  ) -> Option<(String, Vec<crate::protocol_client::DirectUploadAttachment>, bool)> {
    let target_name = {
      let locked = self.inner.lock().await;
      Self::resolve_member_alias_locked(&locked, member_key).unwrap_or_else(|| "Assistant".to_string())
    };
    let chat_key = format!("group:{group_id}");
    self
      .execute_chat_desktop_action_blocks(
        app,
        &chat_key,
        &target_name,
        raw_reply,
        true,
        group_id,
        &member_key.provider_id,
        &member_key.uuid,
        msg_id,
      )
      .await
  }

  pub(super) async fn append_group_note_followup_message(
    &self,
    app: &AppHandle,
    group_id: &str,
    parent_msg_id: &str,
    member_key: &AccountKey,
    hop_depth: u8,
  ) -> Option<String> {
    let (fid, snap) = {
      let mut locked = self.inner.lock().await;
      let g_idx = locked.store.group_chats.iter().position(|g| g.id == group_id)?;
      let alias = Self::resolve_member_alias_locked(&locked, member_key)
        .unwrap_or_else(|| member_key.uuid.chars().take(6).collect());
      let messages = &mut locked.store.group_chats[g_idx].messages;
      if !messages.iter().any(|message| message.id == parent_msg_id) {
        return None;
      }
      let fid = Uuid::new_v4().hyphenated().to_string();
      messages.push(GroupChatMessage {
        id: fid.clone(),
        role: "assistant".to_string(),
        sender: Some(member_key.clone()),
        sender_name: alias,
        content: String::new(),
        created_at_ms: now_ms(),
        status: GroupReplyStatus::Queued,
        targets: Vec::new(),
        error: None,
        stage_label: Some("Note read, continuing reply…".to_string()),
        hop_depth,
        auto_routed_channel: None,
        media: Vec::new(),
        pending_approval: None,
        remote_id: None,
        note_actions: Vec::new(),
        reply_to_id: Some(parent_msg_id.to_string()),
        task: None,
      });
      if locked.persist().is_err() {
        locked.store.group_chats[g_idx].messages.pop();
        return None;
      }
      (fid, Self::snapshot_from_locked(&locked))
    };
    self.emit_snapshot(app, &snap);
    Some(fid)
  }

  pub(crate) fn resolve_single_note_action_locked(
    store: &mut AccountsStoreFile,
    action: &mut AiNoteActionRecord,
    approve: bool,
  ) -> Result<bool, String> {
    if action.status != AiNoteActionStatus::PendingApproval {
      return Err("This note action was already processed; no need to confirm again".to_string());
    }
    let mut store_mutated = false;
    if !approve {
      action.status = AiNoteActionStatus::Rejected;
      action.summary = Some("This action was ignored".to_string());
      return Ok(false);
    }

    match action.kind {
      AiNoteActionKind::Replace => {
        let found_idx = action
          .note_id
          .as_deref()
          .and_then(|id| store.notes.iter().position(|n| n.id == id));
        if let Some(idx) = found_idx {
          let existing = store.notes[idx].clone();
          action.previous_note = Some(existing);
          let target_mut = &mut store.notes[idx];
          if !action.title.trim().is_empty() {
            target_mut.title = action.title.trim().chars().take(120).collect();
          }
          target_mut.content = action.content.chars().take(50_000).collect();
          if !action.tags.is_empty() {
            target_mut.tags = action.tags.clone();
          }
          if let Some(p) = action.pinned {
            target_mut.pinned = p;
          }
          target_mut.updated_at_ms = now_ms();
          Self::sort_notes_vec(&mut store.notes);
          action.status = AiNoteActionStatus::Executed;
          action.summary = Some("Note rewrite confirmed".to_string());
          store_mutated = true;
        } else {
          action.status = AiNoteActionStatus::Error;
          action.error = Some("The original note no longer exists and cannot be rewritten".to_string());
        }
      }
      AiNoteActionKind::Delete => {
        let found_idx = action
          .note_id
          .as_deref()
          .and_then(|id| store.notes.iter().position(|n| n.id == id));
        if let Some(idx) = found_idx {
          let removed = store.notes.remove(idx);
          action.previous_note = Some(removed);
          action.status = AiNoteActionStatus::Executed;
          action.summary = Some("Note deletion confirmed".to_string());
          store_mutated = true;
        } else {
          action.status = AiNoteActionStatus::Error;
          action.error = Some("Target note no longer exists".to_string());
        }
      }
      _ => {
        return Err("Only rewrite or delete actions need confirmation".to_string());
      }
    }
    Ok(store_mutated)
  }

  pub(crate) fn undo_single_note_action_locked(
    store: &mut AccountsStoreFile,
    action: &mut AiNoteActionRecord,
  ) -> Result<(), String> {
    if action.status != AiNoteActionStatus::Executed {
      return Err("Cannot undo in the current state".to_string());
    }
    if action.kind == AiNoteActionKind::Read {
      return Err("Read actions do not support undo".to_string());
    }
    match action.kind {
      AiNoteActionKind::Create => {
        if let Some(ref nid) = action.note_id {
          store.notes.retain(|n| &n.id != nid);
        }
        action.summary = Some("Creation undone (note removed)".to_string());
      }
      AiNoteActionKind::Append | AiNoteActionKind::Replace => {
        let prev = action
          .previous_note
          .clone()
          .ok_or_else(|| "Missing pre-edit snapshot; cannot undo".to_string())?;
        if let Some(slot) = store.notes.iter_mut().find(|n| n.id == prev.id) {
          *slot = prev;
        } else {
          store.notes.push(prev);
        }
        Self::sort_notes_vec(&mut store.notes);
        action.summary = Some("Pre-edit content restored".to_string());
      }
      AiNoteActionKind::Delete => {
        let prev = action
          .previous_note
          .clone()
          .ok_or_else(|| "Missing pre-delete snapshot; cannot restore".to_string())?;
        if !store.notes.iter().any(|n| n.id == prev.id) {
          store.notes.push(prev);
          Self::sort_notes_vec(&mut store.notes);
        }
        action.summary = Some("Deleted note restored".to_string());
      }
      AiNoteActionKind::Read => unreachable!(),
    }
    action.status = AiNoteActionStatus::Undone;
    Ok(())
  }

  pub(crate) fn resolve_ai_note_action_locked(
    store: &mut AccountsStoreFile,
    scope: &str,
    target_id: &str,
    msg_id: &str,
    action_id: &str,
    approve: bool,
  ) -> Result<bool, String> {
    let mut next_action = {
      let msg = Self::find_message_mut_locked(store, scope, target_id, msg_id)
        .ok_or_else(|| "No matching message record found".to_string())?;
      msg
        .note_actions
        .iter()
        .find(|a| a.id == action_id)
        .cloned()
        .ok_or_else(|| "No matching note action record found".to_string())?
    };
    let store_mutated = Self::resolve_single_note_action_locked(store, &mut next_action, approve)?;
    if let Some(msg) = Self::find_message_mut_locked(store, scope, target_id, msg_id) {
      if let Some(slot) = msg.note_actions.iter_mut().find(|a| a.id == action_id) {
        *slot = next_action;
      }
    }
    Ok(store_mutated)
  }

  pub(crate) fn undo_ai_note_action_locked(
    store: &mut AccountsStoreFile,
    scope: &str,
    target_id: &str,
    msg_id: &str,
    action_id: &str,
  ) -> Result<(), String> {
    let mut next_action = {
      let msg = Self::find_message_mut_locked(store, scope, target_id, msg_id)
        .ok_or_else(|| "No matching message record found".to_string())?;
      msg
        .note_actions
        .iter()
        .find(|a| a.id == action_id)
        .cloned()
        .ok_or_else(|| "No matching note action record found".to_string())?
    };
    Self::undo_single_note_action_locked(store, &mut next_action)?;
    if let Some(msg) = Self::find_message_mut_locked(store, scope, target_id, msg_id) {
      if let Some(slot) = msg.note_actions.iter_mut().find(|a| a.id == action_id) {
        *slot = next_action;
      }
    }
    Ok(())
  }

  pub async fn resolve_ai_note_action(
    &self,
    app: &AppHandle,
    scope: &str,
    target_id: &str,
    msg_id: &str,
    action_id: &str,
    approve: bool,
  ) -> Result<ManagerSnapshot, String> {
    let snap = {
      let mut locked = self.inner.lock().await;
      let store_mutated = Self::resolve_ai_note_action_locked(
        &mut locked.store,
        scope,
        target_id,
        msg_id,
        action_id,
        approve,
      )?;
      locked.persist_message(msg_id)?;
      if store_mutated {
        self.mark_store_dirty();
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn undo_ai_note_action(
    &self,
    app: &AppHandle,
    scope: &str,
    target_id: &str,
    msg_id: &str,
    action_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let snap = {
      let mut locked = self.inner.lock().await;
      Self::undo_ai_note_action_locked(&mut locked.store, scope, target_id, msg_id, action_id)?;
      locked.persist_message(msg_id)?;
      self.mark_store_dirty();
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn add_custom_provider(
    &self,
    app: &AppHandle,
    raw_name: &str,
    raw_short_name: Option<&str>,
    raw_entry_url: &str,
    raw_allowed_hosts: Vec<String>,
  ) -> Result<ManagerSnapshot, String> {
    let name = raw_name.trim().chars().take(40).collect::<String>();
    if name.is_empty() {
      return Err("Site name must not be empty".to_string());
    }
    let parsed_url = Url::parse(raw_entry_url.trim())
      .map_err(|_| "Please enter a valid HTTPS site address (e.g. https://chatgpt.com/)".to_string())?;
    if parsed_url.scheme() != "https"
      || parsed_url.host_str().is_none_or(|h| h.trim().is_empty())
    {
      return Err("Custom sites only support the HTTPS protocol and a valid domain".to_string());
    }
    let short_name = raw_short_name
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(|s| s.chars().take(16).collect::<String>())
      .unwrap_or_else(|| name.chars().take(12).collect());
    let mut allowed_hosts = Vec::new();
    for raw in raw_allowed_hosts {
      let clean = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches('.')
        .split('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
      if !clean.is_empty() && !allowed_hosts.contains(&clean) {
        allowed_hosts.push(clean);
      }
    }
    let snap = {
      let mut locked = self.inner.lock().await;
      if locked.store.custom_providers.len() >= 30 {
        return Err("At most 30 custom sites can be added".to_string());
      }
      let id = format!(
        "custom-{}",
        &Uuid::new_v4().simple().to_string()[..8]
      );
      locked.store.custom_providers.push(CustomProviderRecord {
        id: id.clone(),
        name: name.clone(),
        short_name,
        entry_url: parsed_url.to_string(),
        allowed_hosts,
        created_at_ms: now_ms(),
      });
      crate::providers::sync_custom_providers(&locked.store.custom_providers);
      locked.persist_metadata()?;
      self.mark_store_dirty();
      if let Some(pid) = ProviderId::parse(&id) {
        locked.selected_provider_id = pid;
      }
      locked.notice = Some(format!("Custom isolated site {name} added"));
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn delete_custom_provider(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id =
      ProviderId::parse(raw_provider_id).filter(|p| p.is_custom()).ok_or_else(|| "Invalid custom site identifier".to_string())?;
    #[cfg(desktop)]
    let mut closed_keys = Vec::new();
    let snap = {
      let mut locked = self.inner.lock().await;
      let Some(pos) = locked
        .store
        .custom_providers
        .iter()
        .position(|p| p.id == provider_id.as_str())
      else {
        return Err("Target custom site not found".to_string());
      };
      let removed = locked.store.custom_providers.remove(pos);
      let mut dropped_keys = Vec::new();
      locked.store.accounts.retain(|a| {
        if a.provider_id == provider_id {
          dropped_keys.push(AccountKey {
            provider_id: a.provider_id.clone(),
            uuid: a.uuid.clone(),
          });
          false
        } else {
          true
        }
      });
      for k in &dropped_keys {
        if !locked.store.pending_cleanup.contains(k) {
          locked.store.pending_cleanup.push(k.clone());
        }
        if locked.store.last_committed.as_ref() == Some(k) {
          locked.store.last_committed = None;
        }
        locked.account_page_errors.remove(k);
        locked.cookie_identity_hints.remove(k);
        #[cfg(desktop)]
        if let Some(entry) = locked.warm_pool.remove(k) {
          closed_keys.push((k.clone(), entry));
        }
      }
      for group in &mut locked.store.group_chats {
        group.members.retain(|m| m.provider_id != provider_id);
        group.member_roles.retain(|mr| mr.member.provider_id != provider_id);
        group.thread_bindings.retain(|tb| tb.member.provider_id != provider_id);
      }
      locked.last_active_per_provider.remove(&provider_id);
      if locked
        .active_slot
        .as_ref()
        .is_some_and(|s| s.account_key.provider_id == provider_id)
      {
        locked.active_slot = None;
      }
      if locked.selected_provider_id == provider_id {
        locked.selected_provider_id = ProviderId::muse();
      }
      crate::providers::sync_custom_providers(&locked.store.custom_providers);
      locked.persist_metadata()?;
      self.mark_store_dirty();
      #[cfg(desktop)]
      Self::apply_desktop_layout_locked(app, &locked);
      locked.notice = Some(format!("Custom site {} deleted", removed.name));
      Self::snapshot_from_locked(&locked)
    };
    #[cfg(desktop)]
    for (_, entry) in closed_keys {
      Self::close_warm_entry(app, entry);
    }
    self.retry_pending_cleanups(app).await;
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn export_chat_markdown(
    &self,
    app: &AppHandle,
    raw_filename: &str,
    content: &str,
  ) -> Result<ExportChatMarkdownResponse, String> {
    let filename = {
      let mut cleaned = Self::sanitize_download_filename(raw_filename);
      if !cleaned.to_ascii_lowercase().ends_with(".md") {
        cleaned.push_str(".md");
      }
      cleaned
    };
    #[cfg(desktop)]
    let (saved_path, download_id) = {
      let base_dir = self
        .configured_download_directory()
        .or_else(|| app.path().download_dir().ok().filter(|p| p.is_dir()))
        .unwrap_or_else(|| app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from(".")));
      let dest = Self::write_download_file(&base_dir, &filename, |output| {
        std::io::Write::write_all(output, content.as_bytes())
      })
      .map_err(|err| format!("Failed to save the file: {err}"))?;
      let id = self.download_counter.fetch_add(1, Ordering::SeqCst);
      self.record_recent_download(id, dest.clone());
      (Some(dest.to_string_lossy().to_string()), Some(id))
    };
    #[cfg(mobile)]
    let (saved_path, download_id) = (
      Some(Self::save_mobile_export(app, &filename, content.as_bytes(), "text/markdown").await?),
      None,
    );

    Ok(ExportChatMarkdownResponse {
      filename,
      saved_path,
      download_id,
    })
  }

  pub async fn set_protocol_capture_enabled(
    self: &Arc<Self>,
    app: &AppHandle,
    enabled: bool,
  ) -> Result<ManagerSnapshot, String> {
    self.protocol_capture.store(enabled, Ordering::SeqCst);
    #[cfg(desktop)]
    let wv_labels: Vec<String> = {
      let mut locked = self.inner.lock().await;
      locked.protocol_capture_enabled = enabled;
      locked.notice = Some(if enabled {
        "Protocol packet-capture diagnostics enabled: trigger an authorization click or file upload on an account page, then export the capture in settings".to_string()
      } else {
        "Protocol packet-capture diagnostics disabled".to_string()
      });
      locked
        .warm_pool
        .values()
        .map(|e| e.webview_label.clone())
        .collect()
    };
    #[cfg(desktop)]
    {
      let flag = if enabled { "true" } else { "false" };
      let reset_part = if enabled {
        "if (typeof window.__maamInstallProtoCaptureHooks === 'function') window.__maamInstallProtoCaptureHooks(); if (typeof window.__maamProtoCaptureReset === 'function') window.__maamProtoCaptureReset();"
      } else {
        ""
      };
      let js = format!("(() => {{ try {{ window.__maamProtoCapture = {flag}; {reset_part} }} catch (_) {{}} }})()");
      for label in wv_labels {
        if let Some(wv) = app.get_webview(&label) {
          let _ = wv.eval(&js);
        }
      }
    }
    #[cfg(not(desktop))]
    {
      let _ = app;
      let mut locked = self.inner.lock().await;
      locked.protocol_capture_enabled = enabled;
    }
    let snap = self.get_snapshot().await;
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn export_protocol_capture(
    &self,
    app: &AppHandle,
  ) -> Result<ExportProtocolCaptureResponse, String> {
    #[cfg(not(desktop))]
    {
      let _ = app;
      Err("Exporting protocol packet-capture diagnostics is only supported on desktop".to_string())
    }
    #[cfg(desktop)]
    {
      let (app_data_dir, targets) = {
        let locked = self.inner.lock().await;
        let list = locked
          .warm_pool
          .values()
          .map(|e| {
            let alias = locked
              .store
              .accounts
              .iter()
              .find(|a| a.provider_id == e.account_key.provider_id && a.uuid == e.account_key.uuid)
              .map(|a| a.alias.clone())
              .unwrap_or_else(|| e.account_key.uuid.clone());
            (e.account_key.clone(), alias, e.webview_label.clone())
          })
          .collect::<Vec<_>>();
        (locked.app_data_dir.clone(), list)
      };

      for (_, _, label) in &targets {
        if let Some(wv) = app.get_webview(label) {
          let _ = wv.eval(
            "(() => { try { if (typeof window.__maamScanCaptureScripts === 'function') window.__maamScanCaptureScripts(); } catch (_) {} })()",
          );
        }
      }
      tokio::time::sleep(std::time::Duration::from_millis(1600)).await;

      let mut captured_views = Vec::new();
      let mut entry_count = 0usize;
      let mut script_hint_count = 0usize;
      for (key, alias, label) in targets {
        let Some(wv) = app.get_webview(&label) else {
          continue;
        };
        let (tx, rx) = tokio::sync::oneshot::channel::<String>();
        let tx_cell = Arc::new(std::sync::Mutex::new(Some(tx)));
        let tx_inner = Arc::clone(&tx_cell);
        let eval_script = r#"(() => {
          try {
            return JSON.stringify({
              url: location.href,
              logs: Array.isArray(window.__maamProtoCaptureLogs) ? window.__maamProtoCaptureLogs : [],
              scriptHints: Array.isArray(window.__maamProtoScriptHints) ? window.__maamProtoScriptHints : [],
              scripts: Array.isArray(window.__maamProtoScripts) ? window.__maamProtoScripts : [],
              scanDone: window.__maamProtoScanDone === true
            });
          } catch (e) {
            return JSON.stringify({ url: location.href, error: String(e), logs: [], scriptHints: [], scripts: [], scanDone: false });
          }
        })()"#;
        if wv
          .eval_with_callback(eval_script, move |raw| {
            if let Some(sender) = tx_inner.lock().unwrap().take() {
              let _ = sender.send(raw);
            }
          })
          .is_err()
        {
          continue;
        }
        let Ok(Ok(raw)) = tokio::time::timeout(std::time::Duration::from_millis(1500), rx).await else {
          continue;
        };
        let parsed = serde_json::from_str::<String>(&raw)
          .ok()
          .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
          .or_else(|| serde_json::from_str::<serde_json::Value>(&raw).ok())
          .unwrap_or_else(|| serde_json::json!({ "raw": raw }));
        entry_count += parsed
          .get("logs")
          .and_then(|v| v.as_array())
          .map(|a| a.len())
          .unwrap_or(0);
        script_hint_count += parsed
          .get("scriptHints")
          .and_then(|v| v.as_array())
          .map(|a| a.len())
          .unwrap_or(0);
        captured_views.push(serde_json::json!({
          "providerId": key.provider_id,
          "uuid": key.uuid,
          "alias": alias,
          "capture": parsed,
        }));
      }

      let report = serde_json::json!({
        "exportedAtMs": now_ms(),
        "viewCount": captured_views.len(),
        "entryCount": entry_count,
        "scriptHintCount": script_hint_count,
        "views": captured_views,
      });
      let pretty = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("Failed to serialize the packet-capture log: {e}"))?;

      let app_data_file = app_data_dir.join("protocol-capture.json");
      std::fs::write(&app_data_file, pretty.as_bytes())
        .map_err(|e| format!("Failed to write the packet-capture log: {e}"))?;

      let filename = format!("maam-protocol-capture-{}.json", now_ms() / 1000);
      let base_dir = self
        .configured_download_directory()
        .or_else(|| app.path().download_dir().ok().filter(|p| p.is_dir()))
        .unwrap_or_else(|| app_data_dir.clone());
      let dl_dest = base_dir.join(&filename);
      let (saved_path, download_id) = if std::fs::write(&dl_dest, pretty.as_bytes()).is_ok() {
        let id = self.download_counter.fetch_add(1, Ordering::SeqCst);
        self.record_recent_download(id, dl_dest.clone());
        (Some(dl_dest.to_string_lossy().to_string()), Some(id))
      } else {
        (None, None)
      };

      let app_data_path = app_data_file.to_string_lossy().to_string();
      let mut locked = self.inner.lock().await;
      locked.notice = Some(format!(
        "Packet-capture diagnostics exported ({entry_count} requests/frames, {script_hint_count} script clues): {app_data_path}"
      ));
      let snap = Self::snapshot_from_locked(&locked);
      drop(locked);
      self.emit_snapshot(app, &snap);

      Ok(ExportProtocolCaptureResponse {
        filename,
        saved_path,
        app_data_path,
        download_id,
        entry_count,
        script_hint_count,
      })
    }
  }

  pub async fn reload_account(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "Invalid service identifier".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "Invalid account UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };

    #[cfg(desktop)]
    {
      let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
      let action = {
        let mut locked = self.inner.lock().await;
        let Some(acc) = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == provider_id && a.uuid == uuid)
          .cloned()
        else {
          return Err("No matching account record found".to_string());
        };
        let spec = resolve_provider(&provider_id)
          .ok_or_else(|| "No matching service configuration found".to_string())?;
        if !spec.info.enabled {
          return Err("This service is not open for in-app embedding yet".to_string());
        }
        if acc.provider_id.is_cue() && acc.auth_state == AuthState::Authenticated {
          drop(locked);
          return self.refresh_cue_account_status(app, &uuid).await;
        }
        if Self::uses_native_direct_stage(&acc) {
          drop(locked);
          return self.refresh_lightweight_account_status(app, key, true).await;
        }
        if locked.cue_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
          locked.cue_browser_waiting_uuid = None;
        }
        if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
          locked.hark_browser_waiting_uuid = None;
        }
        let was_active = locked
          .active_slot
          .as_ref()
          .is_some_and(|s| s.account_key == key);
        locked.account_page_errors.remove(&key);
        locked.prewarm_failed.remove(&key);
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
        }
        if was_active {
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          let app_data_dir = locked.app_data_dir.clone();
          let vid = self.view_counter.fetch_add(1, Ordering::SeqCst);
          Some((acc, app_data_dir, vid))
        } else {
          Self::apply_desktop_layout_locked(app, &locked);
          None
        }
      };

      if let Some((account, app_data_dir, vid)) = action {
        return self
          .open_desktop_session(app, account, app_data_dir, next_seq, vid, false)
          .await;
      }
      return Ok(self.get_snapshot().await);
    }

    #[cfg(not(desktop))]
    {
      let locked = self.inner.lock().await;
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .cloned()
      else {
        return Err("No matching account record found".to_string());
      };
      if acc.provider_id.is_cue() && acc.auth_state == AuthState::Authenticated {
        drop(locked);
        return self.refresh_cue_account_status(app, &uuid).await;
      }
      if Self::uses_native_direct_stage(&acc) {
        drop(locked);
        return self.refresh_lightweight_account_status(app, key, true).await;
      }
      Ok(Self::snapshot_from_locked(&locked))
    }
  }

  pub async fn clear_account_data(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "Invalid service identifier".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "Invalid account UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };
    if provider_id.is_cue() {
      self.stop_cue_realtime_listener(&uuid);
      self.clear_pending_cue_login(&uuid);
    }
    if provider_id.is_hark() {
      self.clear_pending_hark_login(&uuid);
    }
    if provider_id.is_dot() {
      self.cancel_pending_dot_oauth_for_uuid(&uuid);
      self.cancel_dot_watchers_for_account(&uuid);
    }
    self.invalidate_windows_protocol_cookie_cache(&key);
    Self::clear_translate_thread_cache_for_account(&provider_id, &uuid);

    let (was_active, closed_desktop_view, dot_profile_dir) = {
      let mut locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return Err("UUID ownership conflicts exist; please complete ownership resolution first".to_string());
      }
      let idx = locked
        .store
        .accounts
        .iter()
        .position(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "No matching account record found".to_string())?;

      let active_matches = locked
        .active_slot
        .as_ref()
        .is_some_and(|s| s.account_key == key);
      if active_matches {
        let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.hide_foreground_slot(app, next_seq, &mut locked).await;
      }

      locked.store.accounts[idx].auth_state = if key.provider_id.is_custom() {
        AuthState::Authenticated
      } else {
        AuthState::LoggedOut
      };
      locked.store.accounts[idx].quota_detail = None;
      locked.store.accounts[idx].quota_text = None;
      locked.store.accounts[idx].quota_percent = None;
      locked.store.accounts[idx].avatar_url = None;
      locked.store.accounts[idx].cookie_expires_at_ms = None;
      locked.store.accounts[idx].cookie_session_only = false;
      locked.account_page_errors.remove(&key);
      locked.cookie_identity_hints.remove(&key);
      if locked.cue_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
        locked.cue_browser_waiting_uuid = None;
      }
      if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
        locked.hark_browser_waiting_uuid = None;
      }
      if locked.dot_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
        locked.dot_browser_waiting_uuid = None;
        locked.dot_oauth_authorize_url = None;
      }
      if !locked.store.pending_cleanup.contains(&key) {
        locked.store.pending_cleanup.push(key.clone());
      }
      locked.persist_metadata()?;

      #[cfg(desktop)]
      let closed = {
        locked.prewarm_failed.remove(&key);
        locked.cookie_checked_at.remove(&key);
        locked.group_context_synced.retain(|(_, k), _| k != &key);
        locked.group_member_context_ids.retain(|(_, k), _| k != &key);
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
          Self::apply_desktop_layout_locked(app, &locked);
          true
        } else {
          false
        }
      };
      #[cfg(not(desktop))]
      let closed = false;

      let pdir = locked.app_data_dir.join("profiles").join(&uuid);
      (active_matches, closed, pdir)
    };

    if provider_id.is_dot() {
      crate::protocol_dot::clear_oauth_credentials(&dot_profile_dir);
    }

    if closed_desktop_view {
      tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }

    match self.delete_profile_for_key(app, &uuid).await {
      Ok(()) => {
        let snap = {
          let mut locked = self.inner.lock().await;
          locked.store.pending_cleanup.retain(|k| k != &key);
          locked.persist_metadata()?;
          Self::snapshot_from_locked(&locked)
        };
        if was_active {
          return self.switch_account_internal(app, key, false).await;
        }
        Ok(snap)
      }
      Err(err) => {
        let snap = self.get_snapshot().await;
        self.emit_snapshot(app, &snap);
        Err(err)
      }
    }
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn update_app_settings(
    self: &Arc<Self>,
    app: &AppHandle,
    minimize_to_tray: bool,
    raw_shortcut: &str,
    auto_approve: Option<bool>,
    isolate_same_proxy_keep_alive: Option<bool>,
    max_warm_desktop_views: Option<u8>,
    idle_reclaim_mins: Option<u16>,
    silent_sync_interval_mins: Option<u16>,
    enable_protocol_transport: Option<bool>,
    ui_zoom_percent: Option<u16>,
    reply_notification_enabled: Option<bool>,
    reply_sound_enabled: Option<bool>,
    reply_sound_preset: Option<String>,
    reply_sound_volume: Option<u8>,
    reply_sound_custom_name: Option<String>,
    reply_sound_custom_data_url: Option<String>,
    clear_reply_sound_custom: Option<bool>,
    notify_only_when_background: Option<bool>,
    download_directory: Option<String>,
    translation_engine: Option<String>,
    translation_target_lang: Option<String>,
    translation_secondary_lang: Option<String>,
    translation_muse_uuids: Option<Vec<String>>,
  ) -> Result<ManagerSnapshot, String> {
    let shortcut = raw_shortcut.trim().to_string();
    if shortcut.chars().count() > 80 {
      return Err("Global shortcut is too long".to_string());
    }

    #[cfg(desktop)]
    let download_directory = download_directory
      .map(|raw| {
        if raw.is_empty() {
          return Ok(None);
        }
        let path = PathBuf::from(raw);
        if !path.is_absolute() || !path.is_dir() {
          return Err("Download directory is unavailable; please reselect it".to_string());
        }
        Ok(Some(path))
      })
      .transpose()?;
    #[cfg(not(desktop))]
    let _ = download_directory;

    let validated_custom_data = if let Some(raw_data) = reply_sound_custom_data_url {
      let trimmed = raw_data.trim().to_string();
      if trimmed.is_empty() {
        None
      } else if !trimmed.starts_with("data:audio/") {
        return Err("Custom notification sound format is not supported; please choose a common audio file".to_string());
      } else if trimmed.len() > 2_900_000 {
        return Err("Custom notification sound file is too large; please choose audio under 2MB".to_string());
      } else {
        Some(trimmed)
      }
    } else {
      None
    };

    let validated_custom_name = reply_sound_custom_name
      .map(|s| s.trim().chars().take(120).collect::<String>())
      .filter(|s| !s.is_empty());

    #[cfg(desktop)]
    let (global_shortcut_active, global_shortcut_error) = {
      let (old_shortcut, old_active) = {
        let locked = self.inner.lock().await;
        (
          locked.store.settings.global_shortcut.clone(),
          locked.global_shortcut_active,
        )
      };
      match Self::apply_global_shortcut_on(app, &shortcut).await {
        Ok(active) => (active, None),
        Err(err) => {
          if old_active && !old_shortcut.trim().is_empty() {
            let _ = Self::apply_global_shortcut_on(app, &old_shortcut).await;
          }
          return Err(err);
        }
      }
    };

    #[cfg(not(desktop))]
    let (global_shortcut_active, global_shortcut_error) = {
      let _ = app;
      (false, None)
    };

    let next_auto_approve = auto_approve.unwrap_or_else(|| self.auto_approve.load(Ordering::SeqCst));

    let (snap, warm_labels, suspended_labels, should_trigger_prewarm) = {
      let mut locked = self.inner.lock().await;
      let previous = locked.store.settings.clone();
      let next_isolate = isolate_same_proxy_keep_alive.unwrap_or(previous.isolate_same_proxy_keep_alive);
      let next_max_warm = max_warm_desktop_views
        .map(normalize_max_warm_desktop_views)
        .unwrap_or_else(|| normalize_max_warm_desktop_views(previous.max_warm_desktop_views));
      let next_idle_reclaim = idle_reclaim_mins
        .map(normalize_idle_reclaim_mins)
        .unwrap_or_else(|| normalize_idle_reclaim_mins(previous.idle_reclaim_mins));
      let next_interval = silent_sync_interval_mins
        .map(|v| v.min(120))
        .unwrap_or(previous.silent_sync_interval_mins);
      let next_protocol = enable_protocol_transport.unwrap_or(previous.enable_protocol_transport);
      let next_ui_zoom = ui_zoom_percent
        .map(normalize_ui_zoom_percent)
        .unwrap_or_else(|| normalize_ui_zoom_percent(previous.ui_zoom_percent));
      let next_reply_notif =
        reply_notification_enabled.unwrap_or(previous.reply_notification_enabled);
      let next_reply_sound = reply_sound_enabled.unwrap_or(previous.reply_sound_enabled);
      let next_reply_preset = reply_sound_preset
        .as_deref()
        .map(normalize_reply_sound_preset)
        .unwrap_or_else(|| normalize_reply_sound_preset(&previous.reply_sound_preset));
      let next_reply_volume = reply_sound_volume
        .map(|v| v.min(100))
        .unwrap_or(previous.reply_sound_volume);
      let (next_custom_name, next_custom_data) = if clear_reply_sound_custom.unwrap_or(false) {
        (None, None)
      } else if let Some(data_url) = validated_custom_data {
        let cname = validated_custom_name
          .or_else(|| previous.reply_sound_custom_name.clone())
          .or_else(|| Some("Custom notification sound".to_string()));
        (cname, Some(data_url))
      } else {
        (
          previous.reply_sound_custom_name.clone(),
          previous.reply_sound_custom_data_url.clone(),
        )
      };
      let next_notify_bg_only =
        notify_only_when_background.unwrap_or(previous.notify_only_when_background);
      if let Some(eng) = translation_engine
        .as_deref()
        .map(str::trim)
        .filter(|s| matches!(*s, "free" | "muse_side_chat" | "brain"))
      {
        locked.store.settings.translation_engine = eng.to_string();
      }
      if let Some(lang) = translation_target_lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
      {
        locked.store.settings.translation_target_lang = lang.chars().take(24).collect();
      }
      if let Some(lang2) = translation_secondary_lang
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
      {
        locked.store.settings.translation_secondary_lang = lang2.chars().take(24).collect();
      }
      if let Some(uuids) = translation_muse_uuids {
        locked.store.settings.translation_muse_uuids = uuids
          .into_iter()
          .map(|s| s.trim().to_ascii_lowercase())
          .filter(|s| !s.is_empty())
          .collect();
      }
      locked.store.settings.minimize_to_tray = minimize_to_tray;
      locked.store.settings.global_shortcut = shortcut;
      locked.store.settings.auto_approve = next_auto_approve;
      locked.store.settings.isolate_same_proxy_keep_alive = next_isolate;
      locked.store.settings.max_warm_desktop_views = next_max_warm;
      locked.store.settings.idle_reclaim_mins = next_idle_reclaim;
      locked.store.settings.silent_sync_interval_mins = next_interval;
      locked.store.settings.enable_protocol_transport = next_protocol;
      locked.store.settings.ui_zoom_percent = next_ui_zoom;
      locked.store.settings.reply_notification_enabled = next_reply_notif;
      locked.store.settings.reply_sound_enabled = next_reply_sound;
      locked.store.settings.reply_sound_preset = next_reply_preset;
      locked.store.settings.reply_sound_volume = next_reply_volume;
      locked.store.settings.reply_sound_custom_name = next_custom_name;
      locked.store.settings.reply_sound_custom_data_url = next_custom_data;
      locked.store.settings.notify_only_when_background = next_notify_bg_only;
      #[cfg(desktop)]
      if let Some(directory) = download_directory {
        locked.store.settings.download_directory = directory;
      }
      if let Err(err) = locked.persist_metadata() {
        locked.store.settings = previous;
        return Err(err);
      }
      #[cfg(desktop)]
      {
        *self.download_directory.write().unwrap() = locked.store.settings.download_directory.clone();
      }
      self.mark_store_dirty();
      #[cfg(desktop)]
      if next_isolate {
        if let Some(active_key) = locked.active_slot.as_ref().map(|s| s.account_key.clone()) {
          Self::evict_same_proxy_group_warm_entries(app, &mut locked, &active_key);
        } else {
          let mut seen_groups: HashSet<(ProviderId, String)> = HashSet::new();
          let needs_auth_members = Self::group_needs_auth_members(&locked);
          let mut entries: Vec<(AccountKey, u64)> = locked
            .warm_pool
            .iter()
            .map(|(k, e)| (k.clone(), e.last_used_ms))
            .collect();
          entries.sort_by_key(|(_, ts)| std::cmp::Reverse(*ts));
          for (k, _) in entries {
            let group = Self::proxy_group_for_key(&locked, &k);
            if !seen_groups.insert(group)
              && locked.in_flight_group_members.get(&k).copied().unwrap_or(0) == 0
              && !needs_auth_members.contains(&k)
            {
              if let Some(entry) = locked.warm_pool.remove(&k) {
                Self::close_warm_entry(app, entry);
              }
            }
          }
        }
      }
      #[cfg(desktop)]
      if next_max_warm < previous.max_warm_desktop_views {
        Self::evict_warm_pool_if_needed(app, &mut locked, None, next_max_warm as usize);
      }
      self.minimize_to_tray.store(minimize_to_tray, Ordering::SeqCst);
      self.auto_approve.store(next_auto_approve, Ordering::SeqCst);
      self.ui_zoom_percent.store(next_ui_zoom, Ordering::SeqCst);
      locked.global_shortcut_active = global_shortcut_active;
      locked.global_shortcut_error = global_shortcut_error;
      #[cfg(desktop)]
      let (labels, suspended_labels) = {
        let labels = locked
          .warm_pool
          .values()
          .map(|e| e.webview_label.clone())
          .collect::<Vec<_>>();
        let suspended = locked
          .warm_pool
          .values()
          .filter(|e| e.suspended.load(Ordering::SeqCst))
          .map(|e| e.webview_label.clone())
          .collect::<std::collections::HashSet<_>>();
        (labels, suspended)
      };
      #[cfg(not(desktop))]
      let (labels, suspended_labels): (Vec<String>, std::collections::HashSet<String>) =
        (Vec::new(), std::collections::HashSet::new());
      (
        Self::snapshot_from_locked(&locked),
        labels,
        suspended_labels,
        (previous.isolate_same_proxy_keep_alive && !next_isolate)
          || next_max_warm > previous.max_warm_desktop_views,
      )
    };

    #[cfg(desktop)]
    {
      let sync_js = format!(
        "(() => {{ try {{ window.__maamAutoApprove = {}; if (typeof window.__maamSyncAutoApproveWatcher === 'function') window.__maamSyncAutoApproveWatcher(); if (window.__maamAutoApprove && typeof window.__maamScanAutoApprove === 'function') window.__maamScanAutoApprove(); }} catch (_) {{}} }})()",
        if next_auto_approve { "true" } else { "false" }
      );
      for (label, wv) in app.webviews() {
        if label == "manager" || suspended_labels.contains(&label) {
          continue;
        }
        let _ = wv.eval(&sync_js);
      }
      Self::apply_ui_zoom_to_webviews(app, snap.settings.ui_zoom_percent, &warm_labels);
      if should_trigger_prewarm {
        let mgr_prewarm = Arc::clone(self);
        let app_prewarm = app.clone();
        tauri::async_runtime::spawn(async move {
          mgr_prewarm.prewarm_next_cold_account(&app_prewarm).await;
        });
      }
    }
    #[cfg(not(desktop))]
    {
      Self::apply_ui_zoom_to_webviews(app, snap.settings.ui_zoom_percent, &warm_labels);
      let _ = (warm_labels, suspended_labels, should_trigger_prewarm);
    }

    if snap.settings.reply_notification_enabled {
      let app_perm = app.clone();
      let _ = tokio::task::spawn_blocking(move || {
        use tauri_plugin_notification::{NotificationExt, PermissionState};
        let notif = app_perm.notification();
        if matches!(
          notif.permission_state(),
          Ok(PermissionState::Prompt | PermissionState::PromptWithRationale)
        ) {
          let _ = notif.request_permission();
        }
      });
    }

    Ok(snap)
  }

  pub async fn reveal_downloaded_file(&self, download_id: u64) -> Result<(), String> {
    #[cfg(desktop)]
    {
      let path = self
        .recent_downloads
        .lock()
        .unwrap()
        .get(&download_id)
        .cloned()
        .ok_or_else(|| "No matching download file record found".to_string())?;
      platform::reveal_path_in_file_manager(&path)
    }
    #[cfg(not(desktop))]
    {
      let _ = download_id;
      Err("Opening local folders is not supported on this platform".to_string())
    }
  }

  pub(super) fn clear_translate_thread_cache_for_account(provider_id: &ProviderId, uuid: &str) {
    let key = translate_thread_cache_key(provider_id, uuid);
    if let Ok(mut map) = translate_thread_urls_map().lock() {
      map.remove(&key);
    }
  }

  async fn run_translate_candidates(
    &self,
    app: &AppHandle,
    engine_label: &str,
    candidates: &[TranslateCandidate],
    app_data_dir: &std::path::Path,
    target_lang_name: &str,
    clipped_text: &str,
    rr_counter: &std::sync::atomic::AtomicUsize,
  ) -> Result<TranslateTextResult, String> {
    let total = candidates.len();
    let start = rr_counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % total;
    let prompt = format!(
      "请将以下内容自然准确地翻译为{target_lang_name}。仅输出翻译后的纯文本，不要复述原文，不要附带时间、解释、引号或前后缀：\n\n{clipped_text}"
    );
    let sys = "你是专业多语种实时翻译助手，只输出翻译后的纯文本。";
    let mut last_err = String::new();
    for offset in 0..total {
      match &candidates[(start + offset) % total] {
        TranslateCandidate::ProtocolAccount {
          key,
          alias,
          provider_label,
          proxy,
          timezone,
        } => {
          let thread_cache_key = translate_thread_cache_key(&key.provider_id, &key.uuid);
          let cached_thread = translate_thread_urls_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&thread_cache_key).cloned());

          let outcome = if key.provider_id.is_dot() {
            let dot_profile_dir = app_data_dir.join("profiles").join(&key.uuid);
            let cookie_header = self
              .read_protocol_cookie_header_for_key(app, key)
              .await
              .unwrap_or_default();
            let has_auth = crate::protocol_dot::has_oauth_credentials(&dot_profile_dir)
              || crate::protocol_dot::has_dot_auth_cookie(&cookie_header);
            if !has_auth {
              last_err = format!("{provider_label} account {alias} is missing login credentials");
              continue;
            }
            match crate::protocol_dot::send_and_stream_reply_with_meta(
              &dot_profile_dir,
              proxy.as_ref(),
              &cookie_header,
              &prompt,
              cached_thread.as_deref(),
              None,
              None,
              false,
            )
            .await
            {
              crate::protocol_client::ProtocolOutcome::Ok(res) => {
                crate::protocol_client::ProtocolOutcome::Ok(res.reply)
              }
              crate::protocol_client::ProtocolOutcome::NeedsAuth(m) => {
                crate::protocol_client::ProtocolOutcome::NeedsAuth(m)
              }
              crate::protocol_client::ProtocolOutcome::FallbackWebView(m) => {
                crate::protocol_client::ProtocolOutcome::FallbackWebView(m)
              }
              crate::protocol_client::ProtocolOutcome::NeedsApproval {
                partial_text,
                thread_url,
                approval,
              } => crate::protocol_client::ProtocolOutcome::NeedsApproval {
                partial_text,
                thread_url,
                approval,
              },
            }
          } else {
            let cookie_header = match self.read_protocol_cookie_header_for_key(app, key).await {
              Ok(c) if !c.trim().is_empty() => c,
              Ok(_) => {
                last_err = format!("{provider_label} account {alias} is missing a login Cookie");
                continue;
              }
              Err(err) => {
                last_err = format!("{provider_label} account {alias} failed to read Cookies: {err}");
                continue;
              }
            };
            if key.provider_id.is_muse() {
              crate::protocol_muse::send_side_chat_prompt(
                &key.uuid,
                proxy.as_ref(),
                &cookie_header,
                &prompt,
              )
              .await
            } else if key.provider_id.is_hark() {
              crate::protocol_hark::send_and_poll_reply(
                proxy.as_ref(),
                &cookie_header,
                timezone.as_deref(),
                &prompt,
                &[],
                cached_thread.as_deref(),
                None,
                None,
              )
              .await
            } else if key.provider_id.is_cue() {
              crate::protocol_cue::send_and_stream_reply(
                proxy.as_ref(),
                &cookie_header,
                timezone.as_deref(),
                &prompt,
                cached_thread.as_deref(),
                None,
              )
              .await
            } else {
              crate::protocol_xiaodou::send_and_stream_reply(
                proxy.as_ref(),
                &cookie_header,
                &prompt,
                false,
                None,
                None,
              )
              .await
            }
          };

          match outcome {
            crate::protocol_client::ProtocolOutcome::Ok(reply) if !reply.text.trim().is_empty() => {
              let turl = reply.thread_url.as_deref().map(str::trim).unwrap_or("");
              if !turl.is_empty() {
                if let Ok(mut map) = translate_thread_urls_map().lock() {
                  map.insert(thread_cache_key, turl.to_string());
                }
              }
              return Ok(TranslateTextResult {
                translated_text: reply.text.trim().to_string(),
                engine: engine_label.to_string(),
                account_name: Some(format!("{provider_label} · {alias}")),
              });
            }
            crate::protocol_client::ProtocolOutcome::Ok(_) => {
              Self::clear_translate_thread_cache_for_account(&key.provider_id, &key.uuid);
              last_err = format!("{provider_label} account {alias} returned empty content");
            }
            crate::protocol_client::ProtocolOutcome::NeedsAuth(msg)
            | crate::protocol_client::ProtocolOutcome::FallbackWebView(msg) => {
              Self::clear_translate_thread_cache_for_account(&key.provider_id, &key.uuid);
              last_err = format!("{provider_label} account {alias}: {msg}");
            }
            crate::protocol_client::ProtocolOutcome::NeedsApproval { .. } => {
              Self::clear_translate_thread_cache_for_account(&key.provider_id, &key.uuid);
              last_err = format!("{provider_label} account {alias} triggered a safety approval");
            }
          }
        }
        TranslateCandidate::ExternalAgent(ext) => {
          let res = match ext.kind {
            ExternalAgentKind::OpenaiApi => {
              crate::group_transport::execute_openai_api_turn(ext, sys, &prompt, |_| {}).await
            }
            ExternalAgentKind::LocalCli => {
              #[cfg(desktop)]
              {
                crate::group_transport::execute_local_cli_turn(
                  ext,
                  &format!("{sys}\n\n{prompt}"),
                  |_| {},
                )
                .await
              }
              #[cfg(not(desktop))]
              {
                Err("Local CLI is not supported on mobile yet".to_string())
              }
            }
          };
          match res {
            Ok(out) if !out.trim().is_empty() => {
              return Ok(TranslateTextResult {
                translated_text: out.trim().to_string(),
                engine: engine_label.to_string(),
                account_name: Some(ext.name.clone()),
              });
            }
            Ok(_) => {
              last_err = format!("External Agent {} returned empty content", ext.name);
            }
            Err(err) => {
              last_err = format!("External Agent {} failed: {err}", ext.name);
            }
          }
        }
      }
    }
    Err(if last_err.is_empty() {
      "Agent translation failed".to_string()
    } else {
      last_err
    })
  }

  pub async fn translate_text(
    &self,
    app: &AppHandle,
    raw_text: &str,
    target_lang_override: Option<&str>,
  ) -> Result<TranslateTextResult, String> {
    let text = raw_text.trim();
    if text.is_empty() {
      return Err("Text to translate must not be empty".to_string());
    }
    let clipped_text: String = text.chars().take(6000).collect();

    let (
      engine,
      default_lang,
      secondary_lang,
      selected_ids,
      candidates,
      app_data_dir,
      brain_candidates,
      relay_enabled,
      relay_pool_id,
      relay_proxy_url,
    ) = {
      let locked = self.inner.lock().await;
      let settings = &locked.store.settings;
      let engine = settings.translation_engine.clone();
      let default_lang = settings.translation_target_lang.clone();
      let secondary_lang = settings.translation_secondary_lang.clone();
      let selected_ids = settings.translation_muse_uuids.clone();

      let make_protocol_candidate = |a: &crate::storage::AccountRecord| -> TranslateCandidate {
        let key = AccountKey {
          provider_id: a.provider_id.clone(),
          uuid: a.uuid.clone(),
        };
        let proxy = Self::resolve_account_effective_proxy(&locked.store, a)
          .ok()
          .flatten();
        let alias = if a.alias.trim().is_empty() {
          a.uuid.clone()
        } else {
          a.alias.clone()
        };
        let provider_label = provider_short_label(&a.provider_id);
        TranslateCandidate::ProtocolAccount {
          key,
          alias,
          provider_label,
          proxy,
          timezone: a.timezone.clone(),
        }
      };

      let selected_lower: std::collections::HashSet<String> = selected_ids
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();
      let mut candidates: Vec<TranslateCandidate> = Vec::new();
      if !selected_lower.is_empty() {
        for a in &locked.store.accounts {
          if !supports_protocol_translation(&a.provider_id) {
            continue;
          }
          let full_id = format!("{}:{}", a.provider_id.as_str(), a.uuid).to_ascii_lowercase();
          let uuid_low = a.uuid.to_ascii_lowercase();
          if !selected_lower.contains(&uuid_low) && !selected_lower.contains(&full_id) {
            continue;
          }
          candidates.push(make_protocol_candidate(a));
        }
        for ext in &locked.store.external_agents {
          if cfg!(not(desktop)) && ext.kind == ExternalAgentKind::LocalCli {
            continue;
          }
          let ext_id = format!("ext:{}", ext.id).to_ascii_lowercase();
          if selected_lower.contains(&ext_id) {
            candidates.push(TranslateCandidate::ExternalAgent(ext.clone()));
          }
        }
      } else {
        let mut proto_accs: Vec<&crate::storage::AccountRecord> = locked
          .store
          .accounts
          .iter()
          .filter(|a| supports_protocol_translation(&a.provider_id) && a.auth_state == AuthState::Authenticated)
          .collect();
        proto_accs.sort_by_key(|a| if a.provider_id.is_muse() { 0u8 } else { 1u8 });
        for a in proto_accs {
          candidates.push(make_protocol_candidate(a));
        }
        for ext in &locked.store.external_agents {
          if ext.kind == ExternalAgentKind::OpenaiApi {
            candidates.push(TranslateCandidate::ExternalAgent(ext.clone()));
          }
        }
      }

      let mut seen_brain_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
      let mut brain_candidates: Vec<TranslateCandidate> = Vec::new();
      for raw_key in &settings.computer_use.local_brain_agent_keys {
        let Some((prefix, id)) = raw_key.trim().split_once(':') else {
          continue;
        };
        let clean_prefix = prefix.trim();
        let clean_id = id.trim();
        if clean_id.is_empty() {
          continue;
        }
        if matches!(clean_prefix, "api" | "cli") {
          if let Some(ext) = locked.store.external_agents.iter().find(|e| e.id == clean_id) {
            if cfg!(not(desktop)) && ext.kind == ExternalAgentKind::LocalCli {
              continue;
            }
            let dedup = format!("ext:{}", ext.id);
            if seen_brain_keys.insert(dedup) {
              brain_candidates.push(TranslateCandidate::ExternalAgent(ext.clone()));
            }
          }
        } else if let Some(pid) = ProviderId::parse(clean_prefix) {
          if supports_protocol_translation(&pid) {
            if let Some(a) = locked.store.accounts.iter().find(|a| {
              a.provider_id == pid
                && a.uuid == clean_id
                && a.auth_state != AuthState::LoggedOut
            }) {
              let dedup = format!("{}:{}", a.provider_id.as_str(), a.uuid);
              if seen_brain_keys.insert(dedup) {
                brain_candidates.push(make_protocol_candidate(a));
              }
            }
          }
        }
      }
      if let Some(bid) = settings.computer_use.local_brain_agent_id.as_deref() {
        if let Some(ext) = locked.store.external_agents.iter().find(|e| e.id == bid) {
          if !(cfg!(not(desktop)) && ext.kind == ExternalAgentKind::LocalCli) {
            let dedup = format!("ext:{}", ext.id);
            if seen_brain_keys.insert(dedup) {
              brain_candidates.push(TranslateCandidate::ExternalAgent(ext.clone()));
            }
          }
        }
      }
      if brain_candidates.is_empty() {
        if let Some(ext) = locked
          .store
          .external_agents
          .iter()
          .find(|e| e.kind == ExternalAgentKind::OpenaiApi)
        {
          brain_candidates.push(TranslateCandidate::ExternalAgent(ext.clone()));
        }
      }

      (
        engine,
        default_lang,
        secondary_lang,
        selected_ids,
        candidates,
        locked.app_data_dir.clone(),
        brain_candidates,
        settings.relay_proxy.enabled,
        settings.relay_proxy.pool_id.clone(),
        settings.relay_proxy.manual_url.clone(),
      )
    };

    let smart_default = pick_smart_target_lang(&clipped_text, default_lang.as_str(), secondary_lang.as_str());
    let target_lang = target_lang_override
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .unwrap_or(smart_default);
    let target_lang_name = match target_lang {
      "zh-CN" | "zh" => "简体中文",
      "zh-TW" => "繁體中文",
      "en" | "en-US" => "English",
      "ja" => "日本語",
      "ko" => "한국어",
      "es" => "Español",
      "fr" => "Français",
      "de" => "Deutsch",
      other => other,
    };

    if engine == "muse_side_chat" {
      if candidates.is_empty() {
        return Err(if selected_ids.is_empty() {
          "No logged-in Agent account found; please add and log in to an account in the AI assistant, or check one manually in settings".to_string()
        } else {
          "The selected Agent account for translation does not exist; please reselect it in settings".to_string()
        });
      }
      static RR_IDX_SIDE_CHAT: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
      return self
        .run_translate_candidates(
          app,
          "muse_side_chat",
          &candidates,
          &app_data_dir,
          target_lang_name,
          &clipped_text,
          &RR_IDX_SIDE_CHAT,
        )
        .await;
    }

    if engine == "brain" {
      if brain_candidates.is_empty() {
        return Err(
          "No local built-in brain / Agent account configured yet; please check a logged-in Agent or configure an API under Local brain first"
            .to_string(),
        );
      }
      static RR_IDX_BRAIN: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
      return self
        .run_translate_candidates(
          app,
          "brain",
          &brain_candidates,
          &app_data_dir,
          target_lang_name,
          &clipped_text,
          &RR_IDX_BRAIN,
        )
        .await;
    }

    // Default: "free" translation endpoint
    let relay_proxy_cfg = if relay_enabled {
      let sidecar_proxy = crate::singbox_sidecar::get_relay_local_proxy();
      if sidecar_proxy.is_some() {
        let _ = (&relay_pool_id, &relay_proxy_url);
        sidecar_proxy
      } else {
        #[cfg(desktop)]
        {
          self
            .resolve_external_proxy_url(
              "__translate__",
              "free",
              None,
              relay_pool_id.as_deref(),
              relay_proxy_url.as_deref(),
            )
            .await
            .ok()
            .flatten()
        }
        #[cfg(not(desktop))]
        {
          let _ = (relay_pool_id, relay_proxy_url);
          None
        }
      }
    } else {
      let _ = (relay_pool_id, relay_proxy_url);
      None
    };
    let client = crate::protocol_client::build_protocol_http_client(relay_proxy_cfg.as_ref(), 15)?;
    let url_qs = url::form_urlencoded::Serializer::new(String::new())
      .append_pair("client", "gtx")
      .append_pair("sl", "auto")
      .append_pair("tl", target_lang)
      .append_pair("dt", "t")
      .finish();
    let form_body = url::form_urlencoded::Serializer::new(String::new())
      .append_pair("q", &clipped_text)
      .finish();
    let req_url = format!("https://translate.googleapis.com/translate_a/single?{url_qs}");
    let resp = client
      .post(&req_url)
      .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded; charset=UTF-8")
      .body(form_body)
      .send()
      .await
      .map_err(|e| format!("Free translation request failed: {e}"))?;
    if !resp.status().is_success() {
      return Err(format!("Free translation service returned HTTP {}", resp.status().as_u16()));
    }
    let val: Value = resp
      .json()
      .await
      .map_err(|e| format!("Failed to parse the translation result: {e}"))?;
    let mut out = String::new();
    if let Some(segs) = val.get(0).and_then(|v| v.as_array()) {
      for seg in segs {
        if let Some(part) = seg.get(0).and_then(|v| v.as_str()) {
          out.push_str(part);
        }
      }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
      return Err("No translation result obtained".to_string());
    }
    Ok(TranslateTextResult {
      translated_text: trimmed,
      engine: "free".to_string(),
      account_name: None,
    })
  }
}

fn pick_smart_target_lang<'a>(text: &str, primary: &'a str, secondary: &'a str) -> &'a str {
  let mut han = 0usize;
  let mut kana = 0usize;
  let mut hangul = 0usize;
  let mut latin = 0usize;
  let mut letters = 0usize;

  for ch in text.chars() {
    let code = ch as u32;
    if (0x3040..=0x30FF).contains(&code) || (0x31F0..=0x31FF).contains(&code) {
      kana += 1;
      letters += 1;
    } else if (0xAC00..=0xD7AF).contains(&code) || (0x1100..=0x11FF).contains(&code) {
      hangul += 1;
      letters += 1;
    } else if (0x4E00..=0x9FFF).contains(&code) || (0x3400..=0x4DBF).contains(&code) {
      han += 1;
      letters += 1;
    } else if ch.is_ascii_alphabetic() {
      latin += 1;
      letters += 1;
    }
  }

  let already_primary = if letters == 0 {
    false
  } else {
    match primary {
      "zh-CN" | "zh" | "zh-TW" => kana == 0 && han >= 2 && han * 100 >= letters * 40,
      "en" | "en-US" => latin >= 3 && latin * 100 >= letters * 60,
      "ja" => kana >= 2,
      "ko" => hangul >= 2,
      _ => false,
    }
  };

  if !already_primary {
    return primary;
  }
  if !secondary.is_empty() && secondary != primary {
    return secondary;
  }
  if matches!(primary, "zh-CN" | "zh" | "zh-TW") {
    "en"
  } else {
    "zh-CN"
  }
}
