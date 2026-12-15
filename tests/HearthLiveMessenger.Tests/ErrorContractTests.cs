using System.Net;
using HearthLiveMessenger.Core;
using Microsoft.VisualStudio.TestTools.UnitTesting;

namespace HearthLiveMessenger.Tests
{
    [TestClass]
    public class ErrorContractTests
    {
        [TestMethod]
        public void TwoFactorChallengeIsRecognised()
        {
            var ex = HearthException.FromBody(HttpStatusCode.Unauthorized, "{\"error\":\"two-step code needed\",\"needs2fa\":true}");

            Assert.AreEqual(HttpStatusCode.Unauthorized, ex.StatusCode);
            Assert.AreEqual("two-step code needed", ex.Message);
            Assert.IsTrue(ex.NeedsTwoFactor);
            Assert.IsTrue(ex.IsUnauthorized);
            Assert.IsFalse(ex.IsRateLimited);
        }

        [TestMethod]
        public void OrdinaryUnauthorizedIsNotATwoFactorChallenge()
        {
            var ex = HearthException.FromBody(HttpStatusCode.Unauthorized, "{\"error\":\"wrong username or password\"}");

            Assert.AreEqual("wrong username or password", ex.Message);
            Assert.IsFalse(ex.NeedsTwoFactor);
        }

        [TestMethod]
        public void StandbyIsAHandoffNotAFailure()
        {
            var body = HearthJson.Read<ErrorBody>(
                "{\"error\":\"standby\",\"moving\":true,\"main\":null,\"serving\":\"https://c2.example\"}");
            var ex = new HearthException("standby", HttpStatusCode.ServiceUnavailable, body, 5);

            Assert.IsTrue(ex.IsStandby);
            Assert.AreEqual(5, ex.RetryAfterSeconds);
            Assert.AreEqual("https://c2.example", ex.ServingUrl);
            Assert.IsNull(ex.MainUrl);
            Assert.AreEqual(true, body.Moving);
        }

        [TestMethod]
        public void NonJsonErrorBodyKeepsRawText()
        {
            var ex = HearthException.FromBody(HttpStatusCode.BadGateway, "<html>bad gateway</html>");

            Assert.AreEqual("<html>bad gateway</html>", ex.Message);
            Assert.IsNull(ex.Body);
            Assert.IsFalse(ex.NeedsTwoFactor);
        }

        [TestMethod]
        public void FastifyDefaultShapePrefersItsDetailMessage()
        {
            var ex = HearthException.FromBody((HttpStatusCode)400,
                "{\"statusCode\":400,\"error\":\"Bad Request\",\"message\":\"body must be object\"}");

            Assert.IsNotNull(ex.Body);
            Assert.AreEqual("Bad Request", ex.Body.Error, "Fastify's generic reason still parses");
            Assert.AreEqual(400, ex.Body.StatusCode);
            Assert.AreEqual("body must be object", ex.Message, "the actionable detail wins over the generic reason");
        }

        [TestMethod]
        public void HearthErrorSentenceWinsWhenThereIsNoDetail()
        {
            var ex = HearthException.FromBody(HttpStatusCode.Forbidden,
                "{\"error\":\"this person is not receiving your messages\"}");

            Assert.AreEqual("this person is not receiving your messages", ex.Message);
        }

        [TestMethod]
        public void RateLimitCarriesRetryAfter()
        {
            var body = HearthJson.Read<ErrorBody>("{\"error\":\"too many tries, wait a bit\"}");
            var ex = new HearthException("too many tries, wait a bit", (HttpStatusCode)429, body, 42);

            Assert.IsTrue(ex.IsRateLimited);
            Assert.AreEqual(42, ex.RetryAfterSeconds);
        }

        [TestMethod]
        public void ReusedPasswordFlagIsReadable()
        {
            var body = HearthJson.Read<ErrorBody>("{\"error\":\"you have used that password before\",\"reused\":true}");

            Assert.AreEqual(true, body.Reused);
        }
    }
}
