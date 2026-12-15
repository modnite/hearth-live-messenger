using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// Walks the server's backwards paging (before = ms, response oldest-first) forwards in time.
    /// Used for first load of a room and for reconnect backfill: everything strictly newer than
    /// stopAfterExclusive, returned ascending.
    /// </summary>
    public static class HistoryLoader
    {
        public const int ServerPageCap = 200;

        /// <param name="fetch">(before, limit) -> messages; before null means "newest page".</param>
        /// <param name="stopAfterExclusive">Stop once a page contains nothing newer than this.</param>
        public static async Task<List<Message>> LoadAsync(
            Func<long?, int, CancellationToken, Task<List<Message>>> fetch,
            long? stopAfterExclusive = null,
            int pageSize = 50,
            int maxPages = 200,
            CancellationToken cancellationToken = default(CancellationToken))
        {
            if (fetch == null) throw new ArgumentNullException("fetch");
            if (pageSize < 1) pageSize = 1;
            if (pageSize > ServerPageCap) pageSize = ServerPageCap;
            if (maxPages < 1) maxPages = 1;

            var collected = new List<Message>();
            var seen = new HashSet<string>(StringComparer.Ordinal);
            long? before = null;

            for (int page = 0; page < maxPages; page++)
            {
                cancellationToken.ThrowIfCancellationRequested();

                var batch = await fetch(before, pageSize, cancellationToken).ConfigureAwait(false);
                if (batch == null || batch.Count == 0) break;

                bool reachedKnown = false;
                long oldestInBatch = long.MaxValue;

                for (int i = 0; i < batch.Count; i++)
                {
                    var message = batch[i];
                    if (message == null || string.IsNullOrEmpty(message.Id)) continue;

                    if (message.CreatedAt < oldestInBatch) oldestInBatch = message.CreatedAt;

                    if (stopAfterExclusive.HasValue && message.CreatedAt <= stopAfterExclusive.Value)
                    {
                        reachedKnown = true;
                        continue;
                    }

                    if (seen.Add(message.Id)) collected.Add(message);
                }

                if (reachedKnown) break;
                if (batch.Count < pageSize) break;
                if (oldestInBatch == long.MaxValue) break;

                // Server "before" is exclusive, and timestamps can collide, so ask for the same
                // millisecond again; id de-duplication absorbs the overlap.
                before = oldestInBatch;
            }

            collected.Sort(MessageStore.Compare);
            return collected;
        }
    }
}
