using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class HistoryLoaderTests
    {
        private static List<Message> Corpus(int count)
        {
            var list = new List<Message>();
            for (int i = 0; i < count; i++)
                list.Add(new Message { Id = "m" + i.ToString("D4"), RoomId = "r1", CreatedAt = 1000 + i });
            return list;
        }

        /// <summary>Mimics GET /api/rooms/:id/messages: newest `limit` strictly below `before`, ascending.</summary>
        private static Func<long?, int, CancellationToken, Task<List<Message>>> Server(List<Message> all)
        {
            return (before, limit, ct) =>
            {
                IEnumerable<Message> query = all;
                if (before.HasValue) query = query.Where(m => m.CreatedAt < before.Value);
                var page = query.Reverse().Take(limit).Reverse().ToList();
                return Task.FromResult(page);
            };
        }

        [TestMethod]
        public async Task LoadsEntireHistoryAcrossPages()
        {
            var all = Corpus(250);
            var result = await HistoryLoader.LoadAsync(Server(all), null, 50, 100);

            Assert.AreEqual(250, result.Count);
            Assert.AreEqual("m0000", result.First().Id);
            Assert.AreEqual("m0249", result.Last().Id);
            Assert.AreEqual(250, result.Select(m => m.Id).Distinct().Count());
        }

        [TestMethod]
        public async Task StopsAtKnownBoundary()
        {
            var all = Corpus(250);
            var result = await HistoryLoader.LoadAsync(Server(all), 1200, 50, 100);

            Assert.AreEqual(49, result.Count, "everything strictly newer than 1200");
            Assert.AreEqual("m0201", result.First().Id);
            Assert.AreEqual("m0249", result.Last().Id);
        }

        [TestMethod]
        public async Task FirstPageOnlyWhenAskedForOnePage()
        {
            var all = Corpus(250);
            var result = await HistoryLoader.LoadAsync(Server(all), null, 50, 1);

            Assert.AreEqual(50, result.Count);
            Assert.AreEqual("m0200", result.First().Id);
            Assert.AreEqual("m0249", result.Last().Id);
        }

        [TestMethod]
        public async Task EmptyRoomYieldsEmptyList()
        {
            var result = await HistoryLoader.LoadAsync(Server(new List<Message>()), null, 50, 10);

            Assert.AreEqual(0, result.Count);
        }

        [TestMethod]
        public async Task PartialLastPageEndsTheWalk()
        {
            var all = Corpus(12);
            int calls = 0;
            Func<long?, int, CancellationToken, Task<List<Message>>> fetch = (before, limit, ct) =>
            {
                calls++;
                return Server(all)(before, limit, ct);
            };

            var result = await HistoryLoader.LoadAsync(fetch, null, 50, 100);

            Assert.AreEqual(12, result.Count);
            Assert.AreEqual(1, calls, "a short page means the beginning of the room");
        }

        [TestMethod]
        public async Task PageSizeIsClampedToServerCap()
        {
            var all = Corpus(300);
            int observedLimit = 0;
            Func<long?, int, CancellationToken, Task<List<Message>>> fetch = (before, limit, ct) =>
            {
                observedLimit = limit;
                return Server(all)(before, limit, ct);
            };

            await HistoryLoader.LoadAsync(fetch, null, 5000, 5);

            Assert.AreEqual(HistoryLoader.ServerPageCap, observedLimit);
        }

        [TestMethod]
        public async Task MaxPagesIsHonoured()
        {
            var all = Corpus(1000);
            var result = await HistoryLoader.LoadAsync(Server(all), null, 50, 3);

            Assert.AreEqual(150, result.Count);
            Assert.AreEqual("m0850", result.First().Id);
        }

        [TestMethod]
        public async Task DuplicateIdsAcrossPagesAreCollapsed()
        {
            var all = Corpus(60);
            Func<long?, int, CancellationToken, Task<List<Message>>> fetch = (before, limit, ct) =>
            {
                // Deliberately re-serve the newest message on every page.
                var page = Server(all)(before, limit, ct).Result;
                page.Add(all[all.Count - 1]);
                return Task.FromResult(page);
            };

            var result = await HistoryLoader.LoadAsync(fetch, null, 50, 10);

            Assert.AreEqual(60, result.Select(m => m.Id).Distinct().Count());
        }

        [TestMethod]
        public async Task NullFetchIsRejected()
        {
            try
            {
                await HistoryLoader.LoadAsync(null);
                Assert.Fail("expected ArgumentNullException");
            }
            catch (ArgumentNullException)
            {
            }
        }

        [TestMethod]
        public async Task CancellationIsObserved()
        {
            var cts = new CancellationTokenSource();
            cts.Cancel();

            try
            {
                await HistoryLoader.LoadAsync(Server(Corpus(10)), null, 50, 10, cts.Token);
                Assert.Fail("expected cancellation");
            }
            catch (OperationCanceledException)
            {
            }
        }
    }
}
