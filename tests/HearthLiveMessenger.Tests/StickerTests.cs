using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Newtonsoft.Json;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class StickerTests
    {
        [TestMethod]
        public void KnowsAServerStickerByItsAttachmentName()
        {
            Assert.AreEqual("HqU5BnlcvUMcIP", StickerService.StickerIdFromFileName("sticker-HqU5BnlcvUMcIP.webp"));
            Assert.IsNull(StickerService.StickerIdFromFileName("sticker-short.webp"));
            Assert.IsNull(StickerService.StickerIdFromFileName("photo.webp"));
            Assert.IsNull(StickerService.StickerIdFromFileName("sticker-../../etc.webp"));
            Assert.IsNull(StickerService.StickerIdFromFileName(null));
        }

        [TestMethod]
        public void ReadsTheServersStickerState()
        {
            var state = JsonConvert.DeserializeObject<StickerState>(
                "{\"rev\":7,\"packs\":[{\"id\":\"neofox\",\"title\":\"Neofox\",\"author\":\"Volpeon\",\"licence\":\"CC BY-NC-SA 4.0 — https://x\",\"stickers\":[{\"id\":\"abcdefgh1\",\"emoji\":\"🦊\",\"keywords\":\"fox happy\",\"thumb\":\"/api/stickers/files/abcdefgh1?size=160\"}]}],\"favourites\":[],\"recents\":[],\"mine\":[]}");
            Assert.AreEqual(7, state.Rev);
            Assert.AreEqual("Volpeon · CC BY-NC-SA 4.0", state.Packs[0].Credit);
            var sticker = state.Packs[0].Stickers[0];
            Assert.AreEqual("sticker-abcdefgh1.webp", sticker.FileName);
            Assert.IsTrue(sticker.Matches("FOX"));
            Assert.IsTrue(sticker.Matches("🦊"));
            Assert.IsFalse(sticker.Matches("cat"));
        }

        [TestMethod]
        public void NamesSentGifsSafely()
        {
            var gif = new GifItem { Id = "../a b/c", Full = new GifMedia { Mime = "image/webp" } };
            Assert.AreEqual("abc.webp", gif.FileName);
            Assert.AreEqual("gif.gif", new GifItem { Id = "///" }.FileName);
            Assert.AreEqual("KLIPY", new GifStatus { Provider = "klipy" }.Label);
            Assert.AreEqual("GIFs", new GifStatus { Provider = "web" }.Label);
        }

        [TestMethod]
        public void ParsesTheStickersChangedFrame()
        {
            var ev = RealtimeEvent.Parse("{\"t\":\"stickers.changed\",\"rev\":12}");
            Assert.AreEqual(RealtimeEventKind.StickersChanged, ev.Kind);
        }
    }
}
