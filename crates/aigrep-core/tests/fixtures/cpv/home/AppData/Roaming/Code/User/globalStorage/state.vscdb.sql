CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
INSERT INTO ItemTable VALUES ('chat.ChatSessionStore.index', '{"version":1,"entries":{"11111111-aaaa-4aaa-8aaa-000000000004":{"sessionId":"11111111-aaaa-4aaa-8aaa-000000000004","title":"Regex for semver","lastMessageDate":1764500540000,"isEmpty":false}}}');
