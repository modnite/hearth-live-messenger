using System;
using System.Collections.Generic;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// Ordered, de-duplicated transcript for one room. Message ids are stable, but the same
    /// message arrives from history paging, the live "message" frame, and reconnect backfill,
    /// so every insert has to be idempotent. Ordering is (createdAt, id) because the server
    /// timestamps are millisecond-resolution and can collide.
    /// </summary>
    public sealed class MessageStore
    {
        private readonly List<Message> _ordered = new List<Message>();
        private readonly Dictionary<string, Message> _byId = new Dictionary<string, Message>(StringComparer.Ordinal);

        public IReadOnlyList<Message> Messages { get { return _ordered; } }
        public int Count { get { return _ordered.Count; } }
        public bool IsEmpty { get { return _ordered.Count == 0; } }

        /// <summary>Timestamp of the newest known message, or null when empty.</summary>
        public long? NewestAt
        {
            get { return _ordered.Count == 0 ? (long?)null : _ordered[_ordered.Count - 1].CreatedAt; }
        }

        public long? OldestAt
        {
            get { return _ordered.Count == 0 ? (long?)null : _ordered[0].CreatedAt; }
        }

        public Message Newest
        {
            get { return _ordered.Count == 0 ? null : _ordered[_ordered.Count - 1]; }
        }

        /// <summary>
        /// Inserts or refreshes a message. Returns true only when the transcript gained a message,
        /// false for an edit/refresh of something already known (callers use this to avoid
        /// double-notifying on backfill).
        /// </summary>
        public bool AddOrUpdate(Message message)
        {
            if (message == null || string.IsNullOrEmpty(message.Id)) return false;

            Message existing;
            if (_byId.TryGetValue(message.Id, out existing))
            {
                int index = IndexOf(existing);
                _byId[message.Id] = message;
                if (index >= 0) _ordered[index] = message;
                if (Compare(existing, message) != 0) _ordered.Sort(Compare);
                return false;
            }

            _byId[message.Id] = message;
            _ordered.Insert(InsertionIndex(message), message);
            return true;
        }

        public bool Remove(string messageId)
        {
            Message existing;
            if (string.IsNullOrEmpty(messageId) || !_byId.TryGetValue(messageId, out existing)) return false;
            _byId.Remove(messageId);
            int index = IndexOf(existing);
            if (index >= 0) _ordered.RemoveAt(index);
            return true;
        }

        public Message Find(string messageId)
        {
            Message found;
            if (string.IsNullOrEmpty(messageId)) return null;
            return _byId.TryGetValue(messageId, out found) ? found : null;
        }

        public bool Contains(string messageId)
        {
            return !string.IsNullOrEmpty(messageId) && _byId.ContainsKey(messageId);
        }

        /// <summary>Messages with CreatedAt greater than the given timestamp, ascending.</summary>
        public List<Message> Since(long exclusiveCreatedAt)
        {
            var result = new List<Message>();
            for (int i = 0; i < _ordered.Count; i++)
            {
                var m = _ordered[i];
                if (m.CreatedAt > exclusiveCreatedAt) result.Add(m);
            }
            return result;
        }

        public void Clear()
        {
            _ordered.Clear();
            _byId.Clear();
        }

        public void ReplaceAll(IEnumerable<Message> messages)
        {
            Clear();
            if (messages == null) return;
            foreach (var m in messages) AddOrUpdate(m);
        }

        private int IndexOf(Message message)
        {
            int index = _ordered.BinarySearch(message, Comparer<Message>.Create(Compare));
            if (index >= 0) return index;
            // BinarySearch miss: the reference may sit at the bitwise complement position.
            int candidate = ~index;
            if (candidate < _ordered.Count && ReferenceEquals(_ordered[candidate], message)) return candidate;
            for (int i = 0; i < _ordered.Count; i++)
            {
                if (ReferenceEquals(_ordered[i], message)) return i;
            }
            return -1;
        }

        private int InsertionIndex(Message message)
        {
            int index = _ordered.BinarySearch(message, Comparer<Message>.Create(Compare));
            return index >= 0 ? index + 1 : ~index;
        }

        public static int Compare(Message a, Message b)
        {
            if (ReferenceEquals(a, b)) return 0;
            if (a == null) return -1;
            if (b == null) return 1;
            int byTime = a.CreatedAt.CompareTo(b.CreatedAt);
            if (byTime != 0) return byTime;
            return string.CompareOrdinal(a.Id, b.Id);
        }
    }
}
