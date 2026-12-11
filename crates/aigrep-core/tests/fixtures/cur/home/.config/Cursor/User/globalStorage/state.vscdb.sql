PRAGMA journal_mode=WAL;
CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
CREATE TABLE cursorDiskKV (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
INSERT INTO cursorDiskKV VALUES ('composerData:c0000000-0000-4000-8000-000000000001', '{"_v":3,"composerId":"c0000000-0000-4000-8000-000000000001","name":"Offline queue drops","createdAt":1764500000000,"lastUpdatedAt":1764500540000,"modelConfig":{"modelName":"claude-4.5-sonnet-thinking"},"fullConversationHeadersOnly":[{"bubbleId":"b1","type":1}]}');
INSERT INTO cursorDiskKV VALUES ('bubbleId:c0000000-0000-4000-8000-000000000001:b1', '{"type":1,"text":"Why does the offline queue drop writes?","createdAt":1764500000000}');
INSERT INTO cursorDiskKV VALUES ('composerData:c0000000-0000-4000-8000-000000000003', '{"_v":3,"composerId":"c0000000-0000-4000-8000-000000000003","name":"Orders pagination","createdAt":1764560000000}');
INSERT INTO cursorDiskKV VALUES ('agentKv:blob:deadbeef', 'not json');
