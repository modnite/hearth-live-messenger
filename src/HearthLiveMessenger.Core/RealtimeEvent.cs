using System;
using System.Collections.Generic;
using System.Linq;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// Every server -> client frame in server/src/realtime.ts. The wire format is a loose
    /// JSON object discriminated by "t", so the raw document is kept alongside typed accessors.
    /// Unknown types must never throw: the server may add frames at any time without an
    /// apiVersion bump.
    /// </summary>
    public enum RealtimeEventKind
    {
        Unknown = 0,
        Ready,
        Presence,
        Subscribed,
        Message,
        MessageUpdated,
        MessageDeleted,
        Pins,
        Read,
        Typing,
        Nudge,
        RoomUpdated,
        RoomRemoved,
        RoomEvent,
        ContactsChanged,
        CallActive,
        CallRing,
        CallRingStop,
        CallAccepted,
        CallDeclined,
        CallEnd,
        StickersChanged,
    }

    public sealed class RealtimeEvent
    {
        private static readonly Dictionary<string, RealtimeEventKind> ByType =
            new Dictionary<string, RealtimeEventKind>(StringComparer.Ordinal)
            {
                { "ready", RealtimeEventKind.Ready },
                { "presence", RealtimeEventKind.Presence },
                { "subscribed", RealtimeEventKind.Subscribed },
                { "message", RealtimeEventKind.Message },
                { "message.updated", RealtimeEventKind.MessageUpdated },
                { "message.deleted", RealtimeEventKind.MessageDeleted },
                { "pins", RealtimeEventKind.Pins },
                { "read", RealtimeEventKind.Read },
                { "typing", RealtimeEventKind.Typing },
                { "nudge", RealtimeEventKind.Nudge },
                { "room.updated", RealtimeEventKind.RoomUpdated },
                { "room.removed", RealtimeEventKind.RoomRemoved },
                { "room.event", RealtimeEventKind.RoomEvent },
                { "contacts.changed", RealtimeEventKind.ContactsChanged },
                { "call.active", RealtimeEventKind.CallActive },
                { "call.ring", RealtimeEventKind.CallRing },
                { "call.ring.stop", RealtimeEventKind.CallRingStop },
                { "call.accepted", RealtimeEventKind.CallAccepted },
                { "call.declined", RealtimeEventKind.CallDeclined },
                { "call.end", RealtimeEventKind.CallEnd },
                { "stickers.changed", RealtimeEventKind.StickersChanged },
            };

        private RealtimeEvent(string type, JObject raw)
        {
            Type = type ?? string.Empty;
            Raw = raw;
        }

        public string Type { get; private set; }
        public JObject Raw { get; private set; }

        public RealtimeEventKind Kind
        {
            get
            {
                RealtimeEventKind kind;
                return ByType.TryGetValue(Type, out kind) ? kind : RealtimeEventKind.Unknown;
            }
        }

        /// <summary>Returns null for blank input or a document that is not a JSON object.</summary>
        public static RealtimeEvent Parse(string json)
        {
            if (string.IsNullOrWhiteSpace(json)) return null;
            JObject obj;
            try
            {
                obj = JObject.Parse(json);
            }
            catch (JsonException)
            {
                return null;
            }
            if (obj == null) return null;
            var t = obj["t"] as JValue;
            return new RealtimeEvent(t == null ? null : t.Value as string, obj);
        }

        public T Value<T>(string name)
        {
            if (Raw == null) return default(T);
            var token = Raw[name];
            try
            {
                return HearthJson.ToObject<T>(token);
            }
            catch (Exception)
            {
                // A frame whose field has an unexpected type must degrade, never take down the
                // receive loop: newer servers may widen a field's type within apiVersion 1.
                return default(T);
            }
        }

        public string Str(string name) { return Value<string>(name); }
        public bool? Bool(string name) { return Value<bool?>(name); }
        public long? Long(string name) { return Value<long?>(name); }

        public string RoomId { get { return Str("roomId"); } }
        public string UserId { get { return Str("userId"); } }
        public string Id { get { return Str("id"); } }
        public string Text { get { return Str("text"); } }
        public bool? Typing { get { return Bool("typing"); } }
        public long? At { get { return Long("at"); } }

        public Message Message { get { return Value<Message>("message"); } }
        public Room Room { get { return Value<Room>("room"); } }
        public HearthUser User { get { return Value<HearthUser>("user"); } }
        public List<Message> Pinned { get { return Value<List<Message>>("pinned"); } }
        public List<HearthUser> Online { get { return Value<List<HearthUser>>("online"); } }
        public List<CallState> Calls { get { return Value<List<CallState>>("calls"); } }
        public HearthUser Me { get { return Value<HearthUser>("me"); } }

        /// <summary>call.ring / call.active sender details (fields overlap, not identical).</summary>
        public string FromUserId { get { return Str("fromUserId"); } }
        public string FromName { get { return Str("fromName"); } }
        public string StartedBy { get { return Str("startedBy"); } }
        public string StartedByName { get { return Str("startedByName"); } }
        public bool? Ringing { get { return Bool("ringing"); } }
        public List<string> Participants { get { return Value<List<string>>("participants"); } }

        /// <summary>call.active carries its payload flat, not under "call".</summary>
        public CallState AsCallState()
        {
            if (Raw == null) return null;
            try
            {
                return HearthJson.ToObject<CallState>(Raw);
            }
            catch (JsonException)
            {
                return null;
            }
        }

        public override string ToString()
        {
            return Type + (RoomId == null ? string.Empty : " room=" + RoomId);
        }
    }
}
