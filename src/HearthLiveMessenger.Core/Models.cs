using System;
using System.Collections.Generic;
using System.IO;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// One serializer configuration for the whole client.
    /// DateParseHandling.None matters: every Hearth timestamp is Unix milliseconds,
    /// and default Newtonsoft behaviour would try to turn date-like strings into DateTime.
    /// </summary>
    public static class HearthJson
    {
        public static readonly JsonSerializerSettings Settings = new JsonSerializerSettings
        {
            DateParseHandling = DateParseHandling.None,
            NullValueHandling = NullValueHandling.Ignore,
            MissingMemberHandling = MissingMemberHandling.Ignore,
        };

        public static T Read<T>(string json)
        {
            return JsonConvert.DeserializeObject<T>(json, Settings);
        }

        public static string Write(object value)
        {
            return JsonConvert.SerializeObject(value, Settings);
        }

        public static T ToObject<T>(JToken token)
        {
            if (token == null || token.Type == JTokenType.Null) return default(T);
            return token.ToObject<T>(JsonSerializer.Create(Settings));
        }
    }

    public static class PresenceStatus
    {
        public const string Online = "online";
        public const string Away = "away";
        public const string Busy = "busy";
        public const string Invisible = "invisible";
        public const string Offline = "offline";

        public static bool IsSettable(string status)
        {
            return status == Online || status == Away || status == Busy || status == Invisible;
        }
    }

    // Shapes mirror docs/API.md and server/src/db.ts publicUser / roomView / fullMessage.
    // Only avatar and wallpaper may be null; everything else is a string.

    public class HearthUser
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("username")] public string Username { get; set; }
        [JsonProperty("displayName")] public string DisplayName { get; set; }
        [JsonProperty("avatarColor")] public string AvatarColor { get; set; }
        [JsonProperty("avatar")] public string Avatar { get; set; }
        [JsonProperty("wallpaper")] public string Wallpaper { get; set; }
        [JsonProperty("status")] public string Status { get; set; }
        [JsonProperty("statusMessage")] public string StatusMessage { get; set; }

        public bool IsOnline { get { return Status == PresenceStatus.Online; } }
        public bool CanReceiveMessages { get { return Status != PresenceStatus.Offline; } }
    }

    public sealed class RoomMember : HearthUser { }

    /// <summary>Reduced user shape returned by lookup and blocks (server/src/social.ts).</summary>
    public sealed class UserCard
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("username")] public string Username { get; set; }
        [JsonProperty("displayName")] public string DisplayName { get; set; }
        [JsonProperty("avatarColor")] public string AvatarColor { get; set; }
        [JsonProperty("avatar")] public string Avatar { get; set; }
    }

    public class Attachment
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("filename")] public string Filename { get; set; }
        [JsonProperty("mime")] public string Mime { get; set; }
        [JsonProperty("size")] public long Size { get; set; }
        [JsonProperty("width")] public int? Width { get; set; }
        [JsonProperty("height")] public int? Height { get; set; }

        /// <summary>Numeric 0/1 here, unlike room-level encrypted which is a boolean.</summary>
        [JsonProperty("encrypted")] public int Encrypted { get; set; }

        [JsonProperty("envelope")] public string Envelope { get; set; }

        public bool IsEncrypted { get { return Encrypted == 1; } }
        /// <summary>The real type: an encrypted file travels as opaque bytes, and its envelope says what it was.</summary>
        public string RealMime
        {
            get { return IsEncrypted && !string.IsNullOrEmpty(Envelope) ? (E2ee.MimeOf(Envelope) ?? Mime) : Mime; }
        }

        public bool IsImage
        {
            get { var m = RealMime; return m != null && m.StartsWith("image/", StringComparison.OrdinalIgnoreCase); }
        }
    }

    public sealed class Reaction
    {
        /// <summary>snake_case on the wire (server/src/db.ts).</summary>
        [JsonProperty("user_id")] public string UserId { get; set; }

        [JsonProperty("emoji")] public string Emoji { get; set; }
    }

    public sealed class ReplyRef
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("userId")] public string UserId { get; set; }
        [JsonProperty("body")] public string Body { get; set; }
        [JsonProperty("deleted")] public bool Deleted { get; set; }
    }

    public sealed class Message
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("roomId")] public string RoomId { get; set; }
        [JsonProperty("userId")] public string UserId { get; set; }
        [JsonProperty("body")] public string Body { get; set; }
        [JsonProperty("createdAt")] public long CreatedAt { get; set; }
        [JsonProperty("editedAt")] public long? EditedAt { get; set; }
        [JsonProperty("deletedAt")] public long? DeletedAt { get; set; }
        [JsonProperty("replyTo")] public ReplyRef ReplyTo { get; set; }
        [JsonProperty("forwarded")] public bool Forwarded { get; set; }
        [JsonProperty("attachments")] public List<Attachment> Attachments { get; set; }
        [JsonProperty("reactions")] public List<Reaction> Reactions { get; set; }
        [JsonProperty("user")] public HearthUser User { get; set; }

        /// <summary>Set on this device when the text is encrypted and no key here can open it yet.</summary>
        [JsonIgnore] public bool Locked { get; set; }

        public bool HasAttachments { get { return Attachments != null && Attachments.Count > 0; } }
        public bool IsEdited { get { return EditedAt.HasValue; } }
        public bool IsSystemText { get { return string.IsNullOrEmpty(UserId) || User == null; } }
    }

    public sealed class ReadState
    {
        [JsonProperty("userId")] public string UserId { get; set; }
        [JsonProperty("lastReadAt")] public long LastReadAt { get; set; }
    }

    public sealed class Room
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("kind")] public string Kind { get; set; }          // "dm" | "group"
        [JsonProperty("name")] public string Name { get; set; }
        [JsonProperty("topic")] public string Topic { get; set; }
        [JsonProperty("avatar")] public string Avatar { get; set; }
        [JsonProperty("encrypted")] public bool Encrypted { get; set; }
        [JsonProperty("createdAt")] public long CreatedAt { get; set; }
        [JsonProperty("createdBy")] public string CreatedBy { get; set; }
        [JsonProperty("members")] public List<RoomMember> Members { get; set; }
        [JsonProperty("lastMessage")] public Message LastMessage { get; set; }
        [JsonProperty("unread")] public int Unread { get; set; }
        [JsonProperty("archived")] public bool Archived { get; set; }
        [JsonProperty("reads")] public List<ReadState> Reads { get; set; }
        [JsonProperty("pinned")] public List<Message> Pinned { get; set; }
        /// <summary>Milliseconds since 1970 until which this chat is muted for the signed-in person, or null. Kept on the server so every device agrees.</summary>
        [JsonProperty("mutedUntil")] public long? MutedUntil { get; set; }
        /// <summary>How much of this chat reaches the signed-in person: "all", "mentions" or "none". Also kept on the server.</summary>
        [JsonProperty("notifyLevel")] public string NotifyLevel { get; set; }

        public bool IsMuted(long nowMs) { return MutedUntil.HasValue && (MutedUntil.Value == 0 || MutedUntil.Value > nowMs); }
        public string EffectiveNotifyLevel { get { return string.IsNullOrEmpty(NotifyLevel) ? "all" : NotifyLevel; } }

        public bool IsDirect { get { return Kind == "dm"; } }

        /// <summary>DMs carry name "" — the title comes from the other member.</summary>
        public string Title(string selfUserId)
        {
            if (!IsDirect) return Name;
            if (Members == null) return Name;
            foreach (var m in Members)
            {
                if (m != null && m.Id != selfUserId)
                    return string.IsNullOrEmpty(m.DisplayName) ? m.Username : m.DisplayName;
            }
            return Name;
        }

        public RoomMember OtherMember(string selfUserId)
        {
            if (Members == null) return null;
            foreach (var m in Members)
            {
                if (m != null && m.Id != selfUserId) return m;
            }
            return null;
        }
    }

    public sealed class CallDeviceState
    {
        [JsonProperty("mic")] public bool Mic { get; set; }
        [JsonProperty("cam")] public bool Cam { get; set; }
        [JsonProperty("screen")] public bool Screen { get; set; }
        [JsonProperty("reportAt")] public long? ReportAt { get; set; }
    }

    public sealed class CallState
    {
        [JsonProperty("roomId")] public string RoomId { get; set; }
        [JsonProperty("ringing")] public bool Ringing { get; set; }
        [JsonProperty("startedBy")] public string StartedBy { get; set; }
        [JsonProperty("startedByName")] public string StartedByName { get; set; }
        [JsonProperty("startedAt")] public long StartedAt { get; set; }
        [JsonProperty("participants")] public List<string> Participants { get; set; }
        [JsonProperty("states")] public Dictionary<string, CallDeviceState> States { get; set; }
    }

    public sealed class CallToken
    {
        [JsonProperty("url")] public string Url { get; set; }
        [JsonProperty("token")] public string Token { get; set; }
        [JsonProperty("room")] public string Room { get; set; }
    }

    public sealed class ServerInfo
    {
        [JsonProperty("software")] public string Software { get; set; }
        [JsonProperty("name")] public string Name { get; set; }
        [JsonProperty("version")] public string Version { get; set; }
        [JsonProperty("apiVersion")] public int ApiVersion { get; set; }
        [JsonProperty("registration")] public string Registration { get; set; }
        [JsonProperty("features")] public Dictionary<string, bool> Features { get; set; }
        [JsonProperty("limits")] public JObject Limits { get; set; }

        /// <summary>Live server reports a stale 0.1.0 and omits features; gate on apiVersion only.</summary>
        public bool SupportsApiV1 { get { return ApiVersion == 1; } }

        public bool Feature(string name)
        {
            bool value;
            return Features != null && Features.TryGetValue(name, out value) && value;
        }
    }

    public sealed class AuthConfig
    {
        [JsonProperty("registration")] public string Registration { get; set; }
        [JsonProperty("twoStep")] public bool TwoStep { get; set; }
        [JsonProperty("name")] public string Name { get; set; }
        [JsonProperty("motd")] public string Motd { get; set; }
    }

    public sealed class LoginRequest
    {
        [JsonProperty("username")] public string Username { get; set; }
        [JsonProperty("password")] public string Password { get; set; }
        [JsonProperty("code")] public string Code { get; set; }
    }

    public sealed class ErrorBody
    {
        [JsonProperty("error")] public string Error { get; set; }
        [JsonProperty("needs2fa")] public bool? Needs2Fa { get; set; }
        [JsonProperty("reused")] public bool? Reused { get; set; }
        [JsonProperty("moving")] public bool? Moving { get; set; }
        [JsonProperty("main")] public string Main { get; set; }
        [JsonProperty("serving")] public string Serving { get; set; }

        /// <summary>Only Fastify's own failures carry these two; Hearth errors carry a sentence in `error`.</summary>
        [JsonProperty("statusCode")] public int? StatusCode { get; set; }

        [JsonProperty("message")] public string Message { get; set; }

        /// <summary>Fastify puts the useful detail in `message` and a generic reason in `error`.</summary>
        public string BestMessage
        {
            get
            {
                if (!string.IsNullOrWhiteSpace(Message)) return Message;
                return Error;
            }
        }
    }

    public sealed class RememberedDevice
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("token")] public string Token { get; set; }
    }

    public sealed class RememberLoginResult
    {
        [JsonProperty("user")] public HearthUser User { get; set; }
        [JsonProperty("token")] public string Token { get; set; }
    }

    public sealed class MeEnvelope
    {
        [JsonProperty("user")] public HearthUser User { get; set; }
        [JsonProperty("admin")] public bool Admin { get; set; }
    }

    public sealed class RoomsEnvelope
    {
        [JsonProperty("rooms")] public List<Room> Rooms { get; set; }
    }

    public sealed class RoomEnvelope
    {
        [JsonProperty("room")] public Room Room { get; set; }
    }

    public sealed class MessagesEnvelope
    {
        [JsonProperty("messages")] public List<Message> Messages { get; set; }
    }

    public sealed class MessageEnvelope
    {
        [JsonProperty("message")] public Message Message { get; set; }
    }

    public sealed class ContactList
    {
        [JsonProperty("contacts")] public List<string> Contacts { get; set; }
        [JsonProperty("incoming")] public List<HearthUser> Incoming { get; set; }
        [JsonProperty("outgoing")] public List<HearthUser> Outgoing { get; set; }
    }

    public sealed class UsersEnvelope
    {
        [JsonProperty("users")] public List<HearthUser> Users { get; set; }
    }

    public sealed class LookupResult
    {
        [JsonProperty("user")] public UserCard User { get; set; }
        [JsonProperty("relation")] public string Relation { get; set; }   // self|none|contact|outgoing|incoming

        public bool Found { get { return User != null; } }
    }

    public sealed class FriendCode
    {
        [JsonProperty("code")] public string Code { get; set; }
        [JsonProperty("display")] public string Display { get; set; }
    }

    public sealed class BlocksEnvelope
    {
        [JsonProperty("blocked")] public List<UserCard> Blocked { get; set; }
    }

    public sealed class SearchHit
    {
        [JsonProperty("message")] public Message Message { get; set; }
        [JsonProperty("room")] public SearchRoom Room { get; set; }
    }

    public sealed class SearchRoom
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("kind")] public string Kind { get; set; }
        [JsonProperty("name")] public string Name { get; set; }
    }

    public sealed class SearchEnvelope
    {
        [JsonProperty("results")] public List<SearchHit> Results { get; set; }
    }

    public sealed class MediaEnvelope
    {
        [JsonProperty("media")] public List<MediaItem> Media { get; set; }
    }

    public sealed class MediaItem : Attachment
    {
        [JsonProperty("createdAt")] public long CreatedAt { get; set; }
        [JsonProperty("messageId")] public string MessageId { get; set; }
        [JsonProperty("userId")] public string UserId { get; set; }
    }

    public sealed class PinsEnvelope
    {
        [JsonProperty("pinned")] public List<Message> Pinned { get; set; }
    }

    public sealed class AddedMembers
    {
        [JsonProperty("room")] public Room Room { get; set; }
        [JsonProperty("added")] public List<string> Added { get; set; }
        [JsonProperty("skipped")] public List<SkippedMember> Skipped { get; set; }
    }

    public sealed class SkippedMember
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("reason")] public string Reason { get; set; }
    }

    public sealed class TwoStepStatus
    {
        [JsonProperty("enabled")] public bool Enabled { get; set; }
        [JsonProperty("recoveryLeft")] public int RecoveryLeft { get; set; }
    }

    public sealed class TwoStepSetup
    {
        [JsonProperty("secret")] public string Secret { get; set; }
        [JsonProperty("uri")] public string Uri { get; set; }
    }

    public sealed class TwoStepRecovery
    {
        [JsonProperty("recovery")] public List<string> Recovery { get; set; }
    }

    public sealed class LinkPreview
    {
        [JsonProperty("url")] public string Url { get; set; }
        [JsonProperty("title")] public string Title { get; set; }
        [JsonProperty("description")] public string Description { get; set; }
        [JsonProperty("image")] public string Image { get; set; }
        [JsonProperty("siteName")] public string SiteName { get; set; }
    }

    public sealed class PreviewEnvelope
    {
        [JsonProperty("preview")] public LinkPreview Preview { get; set; }
    }

    public sealed class InviteEnvelope
    {
        [JsonProperty("code")] public string Code { get; set; }
    }

    /// <summary>The key that seals this account's backups; the server makes it the first time it is asked for.</summary>
    public sealed class BackupKeyDto
    {
        [JsonProperty("key")] public string Key { get; set; }
        [JsonProperty("id")] public string Id { get; set; }
    }

    public sealed class WrapDto
    {
        [JsonProperty("senderDevice")] public string SenderDevice { get; set; }
        [JsonProperty("keyId")] public string KeyId { get; set; }
        [JsonProperty("eph")] public string Eph { get; set; }
        [JsonProperty("n")] public string N { get; set; }
        [JsonProperty("ct")] public string Ct { get; set; }
    }

    public sealed class DeviceRegistration
    {
        [JsonProperty("wraps")] public List<WrapDto> Wraps { get; set; }
        [JsonProperty("hasGroupKey")] public bool HasGroupKey { get; set; }
    }

    public sealed class E2eeDevice
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("userId")] public string UserId { get; set; }
        [JsonProperty("displayName")] public string DisplayName { get; set; }
        [JsonProperty("publicKey")] public string PublicKey { get; set; }
        [JsonProperty("createdAt")] public long CreatedAt { get; set; }
        [JsonProperty("keyIds")] public List<string> KeyIds { get; set; }
    }

    public sealed class E2eeDevicesEnvelope
    {
        [JsonProperty("devices")] public List<E2eeDevice> Devices { get; set; }
    }

    public sealed class ServerBackupFile
    {
        [JsonProperty("name")] public string Name { get; set; }
        [JsonProperty("size")] public long Size { get; set; }
        [JsonProperty("modifiedAt")] public long ModifiedAt { get; set; }
    }

    public sealed class ServerBackupQuota
    {
        [JsonProperty("used")] public long Used { get; set; }
        [JsonProperty("limit")] public long Limit { get; set; }
        [JsonProperty("maxFile")] public long MaxFile { get; set; }
    }

    public sealed class ServerBackupList
    {
        [JsonProperty("files")] public List<ServerBackupFile> Files { get; set; } = new List<ServerBackupFile>();
        [JsonProperty("quota")] public ServerBackupQuota Quota { get; set; } = new ServerBackupQuota();
    }
}
