export type Server = { id: string; name: string; picture?: string | null; username: string; shown: string; origin: string; encrypted: boolean; signed_in: boolean
  /** An account was asked for there, and its administrator hasn't answered. */
  waiting?: boolean }

export type Status = 'online' | 'away' | 'invisible'
export type Me = {
  id: number; username: string; name: string; avatar_url: string | null; admin: boolean; moderator: boolean
  /** How they chose to be shown. An older server doesn't say. */
  status?: Status
  /** What the server can do that older ones can't. */
  features?: ('chat_only' | 'known_files' | 'reactions' | 'pins' | 'mentions' | 'private_uploads' | 'animated_pictures' | 'capture' | 'room_permissions' | 'moments' | 'media_context' | 'rooms' | 'voice' | 'private')[]
  /** Whether it has a key for SteamGridDB. An older server doesn't say. */
  steamgriddb?: boolean
  permissions: string[]; may_invite_with: string[]; must_change_password: boolean
  restriction: { kind: string; expires_at?: string | null } | null
}

export type Room = { id: number; kind: 'text' | 'voice'; name: string; topic: string | null; position: number; people_limit: number | null; newest?: number; read?: number; /** Unread messages that mention this account. An older server doesn't say. */ mentions?: number[] }
export type Person = { id: number; username: string; name: string; avatar_url: string | null; role: string | null; online: boolean; away?: boolean }
export type InVoice = { user: number; muted: boolean; sharing: boolean; watching: boolean; since: number }
/** Whether something goes through the server or straight from app to app: only one of them, or
 *  directly where that works and over the server where it doesn't. */
export type Route = 'server' | 'prefer-direct' | 'direct'
export type Reaction = { emoji: string; users: number[] }
export type Attached = { type: 'video' | 'image'; id: string }
export type Message = {
  id: number; room: number; deleted: boolean; at: string; user?: number | null; username?: string | null; name?: string
  avatar_url?: string | null; text?: string; reply_to?: number | null; media?: Attached | null; edited_at?: string | null
  /** Not there from a server that doesn't have them. */
  pinned?: boolean; reactions?: Reaction[]
}

export type Uploader = { username: string; name: string; display_name: string | null; avatar_url: string | null } | null
export type Tag = { id: number; name: string; color?: string | null }
export type Game = { /** Not there for one the server doesn't have yet. */ id?: number; steamgriddb_id: number; name: string; release_date?: string | null; icon_url?: string | null; logo_url?: string | null; hero_url?: string | null; /** On a profile: how many are theirs. */ video_count?: number; image_count?: number }
export type Video = {
  video_id: string; extension: string; created_at: string; recorded_at: string | null; updated_at: string; available: boolean
  game_id?: number | null; game_name?: string | null; tags: Tag[]; uploader: Uploader; view_count: number; can_edit?: boolean; can_delete?: boolean
  info: {
    title: string; description: string | null; duration: number; private: boolean; width: number; height: number
    has_480p: boolean; has_720p: boolean; has_1080p: boolean; has_crop: boolean; has_sdr: boolean; framerate?: number | null; has_password?: boolean; session_unlocked?: boolean
  }
}
export type Image = {
  image_id: string; extension: string; created_at: string; updated_at: string; tags: Tag[]; game: Game | null; uploader: Uploader; view_count: number
  info: { title: string; description: string | null; private: boolean; width: number; height: number; has_thumbnail: boolean; has_webp: boolean; file_size?: number | null }
}
export type Profile = {
  username: string; name: string; display_name: string | null; bio: string | null; avatar_url: string | null; banner_url: string | null
  is_self: boolean; can_edit: boolean; profile_public: boolean
  stats: { videos: number; images: number; total_views: number; games?: number }
}
