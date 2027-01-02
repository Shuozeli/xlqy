"""Fresh real-Chrome gate for the unified Web asset selection layer."""

import argparse
import hashlib
import json
import subprocess
import sys
import uuid
from pathlib import Path
from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit
from urllib.request import urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import DEFAULT_CDP_ENDPOINT, E2E_CHROME

sys.path.append(str(Path(__file__).resolve().parents[2] / "tools"))
from check_trunk_mount import audit_served_dist

WISDOM_SKILL = "释家/密宗/003"
NPC001_TARGET_ID = "entity/npc-spawn/debug-preview/actor"
NPC001_TEMPLATE = "npc-template/npc-list/焦二"
NPC002_TEMPLATE = "npc-template/npc-list/烟馆打手"
NPC003_TEMPLATE = "npc-template/npc-list/张大头"
NPC004_TEMPLATE = "npc-template/npc-list/魔盗"
NPC004_NAME = "魔盗"
NPC005_TEMPLATE = "npc-template/npc-list/衡山匪王"
NPC005_NAME = "衡山匪王"
TASK001_TEMPLATE = "npc-template/npc-list/树精"
TASK001_NAME = "树精"
TASK003_TEMPLATE = "npc-template/npc-list/赵虎"
TASK003_NAME = "赵虎"
TASK004_TEMPLATE = "npc-template/npc-list/盖喜"
TASK004_NAME = "盖喜"
TASK005_TEMPLATE = "npc-template/npc-list/刑无量"
TASK005_NAME = "刑无量"
TASK006_TEMPLATE = "npc-template/npc-list/强盗无踪"
TASK006_NAME = "强盗无踪"
TASK007_TEMPLATE = "npc-template/npc-list/王二麻子"
TASK007_NAME = "王二麻子"
ANIMAL005_TEMPLATE = "npc-template/npc-list/野兔"
ANIMAL005_NAME = "野兔"
ANIMAL006_TEMPLATE = "npc-template/npc-list/四角鹿"
ANIMAL006_NAME = "四角鹿"
ANIMAL008_TEMPLATE = "npc-template/npc-list/斑纹虎"
ANIMAL008_NAME = "斑纹虎"
ANIMAL009_TEMPLATE = "npc-template/npc-list/花斑豹"
ANIMAL009_NAME = "花斑豹"
ANIMAL010_TEMPLATE = "npc-template/npc-list/灰熊"
ANIMAL010_NAME = "灰熊"
ANIMAL011_TEMPLATE = "npc-template/npc-list/野猴子"
ANIMAL011_NAME = "野猴子"
ANIMAL012_TEMPLATE = "npc-template/npc-list/绿皮鳄"
ANIMAL012_NAME = "绿皮鳄"
ANIMAL013_TEMPLATE = "npc-template/npc-list/河马"
ANIMAL013_NAME = "河马"
ANIMAL015_TEMPLATE = "npc-template/npc-list/野象"
ANIMAL015_NAME = "野象"
ANIMAL016_TEMPLATE = "npc-template/npc-list/水蓝妖蛛"
ANIMAL016_NAME = "水蓝妖蛛"
ANIMAL017_TEMPLATE = "npc-template/npc-list/多目狼蛛"
ANIMAL017_NAME = "多目狼蛛"
ANIMAL018_TEMPLATE = "npc-template/npc-list/毒蜂王"
ANIMAL018_NAME = "毒蜂王"
ANIMAL019_TEMPLATE = "npc-template/npc-list/野山羊"
ANIMAL019_NAME = "野山羊"
ANIMAL021_TEMPLATE = "npc-template/npc-list/飞天蝙蝠"
ANIMAL021_NAME = "飞天蝙蝠"
ANIMAL022_TEMPLATE = "npc-template/npc-list/蟾蜍妖"
ANIMAL022_NAME = "蟾蜍妖"
ANIMAL024_TEMPLATE = "npc-template/npc-list/狐狸"
ANIMAL024_NAME = "狐狸"
ANIMAL025_TEMPLATE = "npc-template/npc-list/土狼"
ANIMAL025_NAME = "土狼"
ANIMAL026_TEMPLATE = "npc-template/npc-list/黑鹰"
ANIMAL026_NAME = "黑鹰"
ANIMAL027_TEMPLATE = "npc-template/npc-list/红蚂蚁"
ANIMAL027_NAME = "红蚂蚁"
ANIMAL028_TEMPLATE = "npc-template/npc-list/大马蜂"
ANIMAL028_NAME = "大马蜂"
ANIMAL029_TEMPLATE = "npc-template/npc-list/蝙蝠"
ANIMAL029_NAME = "蝙蝠"
ANIMAL030_TEMPLATE = "npc-template/npc-list/眼镜蛇"
ANIMAL030_NAME = "眼镜蛇"
ANIMAL031_TEMPLATE = "npc-template/npc-list/蝮蛇"
ANIMAL031_NAME = "蝮蛇"
ANIMAL032_TEMPLATE = "npc-template/npc-list/竹叶青"
ANIMAL032_NAME = "竹叶青"
ANIMAL033_TEMPLATE = "npc-template/npc-list/碧玉螳螂"
ANIMAL033_NAME = "碧玉螳螂"
ANIMAL034_TEMPLATE = "npc-template/npc-list/赤蜈蚣"
ANIMAL034_NAME = "赤蜈蚣"
ANIMAL035_TEMPLATE = "npc-template/npc-list/蜥蜴"
ANIMAL035_NAME = "蜥蜴"
ANIMAL036_TEMPLATE = "npc-template/npc-list/野蝎子"
ANIMAL036_NAME = "野蝎子"
ANIMAL037_TEMPLATE = "npc-template/npc-list/雪貂"
ANIMAL037_NAME = "雪貂"
ANIMAL038_TEMPLATE = "npc-template/npc-list/刺猬"
ANIMAL038_NAME = "刺猬"
ANIMAL039_TEMPLATE = "npc-template/npc-list/狂牛"
ANIMAL039_NAME = "狂牛"
ANIMAL040_TEMPLATE = "npc-template/npc-list/蓝蝴蝶"
ANIMAL040_NAME = "蓝蝴蝶"
ANIMAL041_TEMPLATE = "npc-template/npc-list/红蝴蝶"
ANIMAL041_NAME = "红蝴蝶"
ANIMAL042_TEMPLATE = "npc-template/npc-list/龙虾妖"
ANIMAL042_NAME = "龙虾妖"
ANIMAL042_CHR = "/Char/地图/华中/洞庭湖底/龙虾妖.chr"
MONSTER001_TEMPLATE = "npc-template/npc-list/拾骨骷髅"
MONSTER001_NAME = "拾骨骷髅"
MONSTER002_TEMPLATE = "npc-template/npc-list/流星骷髅"
MONSTER002_NAME = "流星骷髅"
MONSTER003_TEMPLATE = "npc-template/npc-list/鬼火骷髅"
MONSTER003_NAME = "鬼火骷髅"
MONSTER004_TEMPLATE = "npc-template/npc-list/暗灵恶骨"
MONSTER004_NAME = "暗灵恶骨"
RENDER_STATE = "JSON.parse(window.xlqy_render())"
CARRIED_ITEM = (
    RENDER_STATE + ".ui_trace.nodes.some(n=>n.visible&&n.id==='cursor.carried-item')"
)
GROUND_ORIGIN_SETTLED = (
    "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
    "return p?.moving===false&&p.path_waiting===false"
    "&&p.route_destination===null&&p.waypoints_remaining===0"
    "&&p.run_active===false;})()"
)
EXPECTED_ASSETS = {
    "wisdom-v2": (
        "skills/source-40b0a6a15de7f0c0136255a31e67dc6ccfe8b5d8b7f89e723efd82d8cf644461_icon.png",
        "c580de8f80fc38427fcf1d081e88daf1a710c59a799d16c35338fedbf3467d19",
    ),
    "npc005-attack-v2": (
        "enemies/sheets/135facfa73caa183e0db.png",
        "e2a54a2d69dca5cb627fcbad7d46867fb704306f6c0f21c3af8f5de81bcef426",
    ),
    "npc005-stand-v2": (
        "enemies/sheets/e4dda4914cfad9c6ed5f.png",
        "6c5d3c6bab5fd5d7c2a1e88e3c4b601e13cf663da9e953c8e087a071ebc97ed5",
    ),
    "npc005-death-v2": (
        "enemies/sheets/addefac273eec51a792a.png",
        "dcda6068e0ace9b03e95230f1831aacaab6dac38a9d9c2a2ca042564a520fb91",
    ),
    "npc005-run-v2": (
        "enemies/sheets/edc89fbc42146236fd12.png",
        "dca3cc9471858759ec9be751f5d59f03794f119577aff5f77bed373da5830c01",
    ),
    "task001-attack-v2": (
        "enemies/sheets/c09aa823f60ac951145b.png",
        "9f904d3b5699543b168de72891e7a7e143b36b1b2049c34f2c032d86ce2f26f5",
    ),
    "task001-stand-v2": (
        "enemies/sheets/feeee18078e8dd537b5f.png",
        "bf0160a8a71a188194c1a542cfbb78816b81febb4c437900e03172e4cdcde317",
    ),
    "task001-run-v2": (
        "enemies/sheets/478721698cae548dd8ae.png",
        "c8b3b8259bbff80c16364acd3f3d6b3ba87ae252506e63123c19c3bb2e5fb183",
    ),
    "task001-death-v2": (
        "enemies/sheets/4a84375b99cfa9857ecd.png",
        "1877ab9171543d8964298b2b76b3262f5ff35abb0c044758f1a6fa6ddf504a80",
    ),
    "task003-attack-v2": (
        "enemies/sheets/6f7dbedc66c877cb6e49.png",
        "885e2fb3e98d8a3c45947659dcc55fc87e1888e9f19ec27a33ad8cd198d1916e",
    ),
    "task003-stand-v2": (
        "enemies/sheets/0bb623c0cf8fa0b7626e.png",
        "0409f16dab4a4f16e46380f93585d33799ed7336fa3f809d16e3f8b603ab201d",
    ),
    "task003-run-v2": (
        "enemies/sheets/dbfe1a559200a4823608.png",
        "9a582f337754510d25b96f4b9cb11c174a601bfed781a4a7b44db19ea55faa57",
    ),
    "task003-death-v2": (
        "enemies/sheets/8c320a8451f40a41728d.png",
        "394b409d5b4a836651d90c2bfa67281cb2cacee8b80e2a1e4bcaf0ca1853b3f2",
    ),
    "task004-attack-v2": (
        "enemies/sheets/4fe11a8e719fe5d90ce1.png",
        "3d7b3df562c20d7e6491379b45d91b069cac4f9f41fcd2c8303cd2900d612702",
    ),
    "task004-stand-v2": (
        "enemies/sheets/aebce992d3559111a1d7.png",
        "9335719cbe630db578498829fafbc1c90b5713c6f1019add35edcf3f456e859c",
    ),
    "task004-run-v2": (
        "enemies/sheets/1b64bf45df405a19c418.png",
        "dd7e142fbca778ba1af6237344fea30d66eebccd7317e9120bea6b7fb6cb721e",
    ),
    "task004-death-v2": (
        "enemies/sheets/f0a3133d00209a033f66.png",
        "8369ff86684dac3eac5e714d280602049a48ecff94b2dc707cb0b12ff2cc60b0",
    ),
    "task005-attack-v2": (
        "enemies/sheets/924e1653fbd98ba94e96.png",
        "305423552fec4f5dea786855d19934461b9d5f3f46af3a293d97678dd6dcfbcb",
    ),
    "task005-stand-v2": (
        "enemies/sheets/73b7998247275c78cd09.png",
        "03cdf589bae572ea4b4615387faab54cfffa172962cf944a46180330fc16c1ae",
    ),
    "task005-run-v2": (
        "enemies/sheets/5aa033c5b57179e95a2e.png",
        "bf9ec8976af9d0633364a9d11134ab47339a5d6a9cca7f490079ae5f29a825e7",
    ),
    "task005-death-v2": (
        "enemies/sheets/33443160473a1ac921b0.png",
        "c0514f2d419803e829ffc5c8f4a09244659e6cc4bbd8de8b1d487e832d311239",
    ),
    "task006-attack-v2": (
        "enemies/sheets/57526edb33615936d906.png",
        "48985e46355f630f34325148cdde9c59928bc109702b1407f5a7bf05437378ca",
    ),
    "task006-stand-v2": (
        "enemies/sheets/124a842a8d7d33d81483.png",
        "933155e3a7361c7ad49dec629d0a3a77954f31b1c50a4ec5d2a1df1aa8e201be",
    ),
    "task006-run-v2": (
        "enemies/sheets/e7bb72698d2122e31493.png",
        "9a1d6255098cceefb2f617de092bd1bed7a181b37440a4d4082521a8c8a1af2e",
    ),
    "task006-death-v2": (
        "enemies/sheets/673c92b4c52264bcb973.png",
        "29483bd60135898edee85fbe8f31c56fca3d3e77c7655de95fabf25cc2eaa630",
    ),
    "task007-attack-v2": (
        "enemies/sheets/b26cdfa4c2788723819a.png",
        "3f06395b584e5c5b4994f077c1a3daf5dd0b84102f4113de6ee7f5e67cf31e3d",
    ),
    "task007-stand-v2": (
        "enemies/sheets/68a451eaa5d671046e76.png",
        "fe37f1ad30f55317555e530abb10598472be82be8918f62b7460094debfdcf88",
    ),
    "task007-run-v2": (
        "enemies/sheets/f4e5ed177309f5974f45.png",
        "46c252711882e3b5cae8e8a1555dffbd3ec7253094715b19ab8056da7599dac7",
    ),
    "task007-death-v2": (
        "enemies/sheets/bca6a7831f904a71b678.png",
        "9f603293f113a3c631d82ffc4936e15bcac31856663d0a73038b147f19ac1fcd",
    ),
    "animal005-attack-v2": (
        "enemies/sheets/736458ace93837dd4e84.png",
        "d45c1264d3523e6ed2423e77dfb60afe32dacdaa146987e9e213316ebe2e842e",
    ),
    "animal005-stand-v2": (
        "enemies/sheets/ab3619f5f28d87568a79.png",
        "7d5cd26796c641ea262f7c97a7b14f4a7f9b0e7fd78ac465995331353896787a",
    ),
    "animal005-death-v2": (
        "enemies/sheets/8eabfcf6a57b89ac9f7d.png",
        "b7bbc1d594c8607981c8ff9c2546ff47761ef46f3741e0931bfa9b2d6aa2b6f3",
    ),
    "animal005-run-v2-with-original-directions": (
        "enemies/sheets/b9fafbf98cb45309481b.png",
        "4643034cd143c6bb6f4fdf0d9e6db96575a9325de18b5f2f6e8968193892c271",
    ),
    "animal006-attack-v2": (
        "enemies/sheets/38c6fc106e6983ca16d5.png",
        "8f380d1a1cb3265a76f9f1ee92afc5e2395ed3fa9977102f1bfaf38d37d6b124",
    ),
    "animal006-stand-v2": (
        "enemies/sheets/7889e09ca222a23d06a3.png",
        "f9f9b189fd57b9cfd1eb314bdc76f6efbc0301ad1ddbd2c52bd6ce35f8a4e222",
    ),
    "animal006-run-v2": (
        "enemies/sheets/f0acf4f56fea7b0f5221.png",
        "c2e745a8ec79ce73642e9e827bebd555d938155e13e0810f0d1bf10004450c9c",
    ),
    "animal006-death-v2": (
        "enemies/sheets/0846a05b5f9198f07a5c.png",
        "8d628df12f68b8f6ce2790b2827d6565c2c0a849cf45afbfbc2b6b7e1deddcfb",
    ),
    "animal008-attack-v2": (
        "enemies/sheets/8afbe0dc8fdf844f1d7b.png",
        "75d6575d5fdeb4637ecc839013a2170a818c670c5b74ace0e2bc60ad8cd0bf40",
    ),
    "animal008-stand-v2": (
        "enemies/sheets/0dff8c908e993b670813.png",
        "5b4cd902d42bcc273a27655522fc25ffb26c24e234a3cb82a7d81464174a725b",
    ),
    "animal008-death-v2": (
        "enemies/sheets/4b1e194aabb30719676e.png",
        "ca4d68a7405604b9f4e42559865e945bf938165d1cb5b7bc168a34ac83b9fc7d",
    ),
    "animal008-run-v2": (
        "enemies/sheets/219daec518c312c52bee.png",
        "5098a64da68cb5e7bfd75bb8dc66da920ce0fdbf89872169957a0f574db7c9ee",
    ),
    "animal009-attack-v2": (
        "enemies/sheets/98101eba32a88c10deaa.png",
        "ba2acbd7dd8d3061f467ace4d6fe8228a5abe086cc77dc2a9f13c2a153aa3b65",
    ),
    "animal009-stand-v2": (
        "enemies/sheets/f70cbce933843ba63ee8.png",
        "6fdfacc7b445bd5e778b73e215f71e175c149bd33da1befe244d111457a6f467",
    ),
    "animal009-run-v2": (
        "enemies/sheets/ca93fc0870e63477bebe.png",
        "60e6ec82916901db7fbb1cf02298054aea9d8d69367d6e90279c1e1649fe9527",
    ),
    "animal009-death-v2": (
        "enemies/sheets/519ce7ac2f187f8f244a.png",
        "e7ef4ee2f0dd2d7adc06e7b45780994f3f344bfe096fbd569c5a91a0bdaf2b1c",
    ),
    "animal010-attack-v2": (
        "enemies/sheets/eeb33f5cab996486a2ee.png",
        "c3edb181fd56203b142ea1470cc4baeaab0161a248123ddf6d6396cfa25b410e",
    ),
    "animal010-stand-v2": (
        "enemies/sheets/0a0d16f1cc5e344f602c.png",
        "837c8a0aac7bb27d971709720e21a555cb35af40b6c48aaf3e7dda1945566b4f",
    ),
    "animal010-run-v2": (
        "enemies/sheets/22f70024ad03948847b0.png",
        "204c80abfaf5cc437037cb06ada6af5922bb3b4319b923f5436e9ea7e1987ab5",
    ),
    "animal010-death-v2": (
        "enemies/sheets/aa85b98b4665f0d7c4fe.png",
        "9525d31177efeb5f93ee5b2f4a695f8ce1d5c833cadc3bbb3f4ae634e2951cd8",
    ),
    "animal011-attack-v2": (
        "enemies/sheets/517c7f7e13c54fcd67d5.png",
        "a79963656fb4a76ff48ab0697c04bf283244a286ae06263720f6063440203ad3",
    ),
    "animal011-death-v2": (
        "enemies/sheets/42cc0319474794bd2acb.png",
        "a187e935a6c07869d2e47c976225ead85cb3633ec441ed3a90c5c6e14b6cb1e9",
    ),
    "animal011-stand-v2": (
        "enemies/sheets/80768d1c0d74106bd4b2.png",
        "61686384451cae83ec654d45e46c014e9c5a0940efa37133ad149ab4463ba8e0",
    ),
    "animal011-run-v2": (
        "enemies/sheets/0aac4fa907e8781b0eb7.png",
        "9e5cceb2c6ac256e0d87570bdbfb533d6817a98673c26972c8dbeb4499c48c21",
    ),
    "animal012-attack-v2": (
        "enemies/sheets/7e7f16896f7aab491d20.png",
        "8f4998d2043cd202a99334b7ac0892994448a9b44c475596bba79930320161a9",
    ),
    "animal012-death-v2": (
        "enemies/sheets/799d9dd82420143cc990.png",
        "e040209aec41895aac63f538c7f1b7b27de3b23d8b685a901e379ac0c18609ec",
    ),
    "animal012-stand-v2": (
        "enemies/sheets/8221fdf05c808a90854a.png",
        "915aad031f21815d2627a1f55ec9990fbfd7172bb8cd9d6a9e5cb5a23893f491",
    ),
    "animal012-run-v2": (
        "enemies/sheets/40842006af33be3a4ef8.png",
        "e12fd8470cc2001c9660f5cd54f243a1ba6fa41cc16f8d01dfd6763a13c13a8a",
    ),
    "animal013-stand-v2": (
        "enemies/sheets/459a8ba546b96b65543e.png",
        "a3c3309f0b07acfc3e72b6d8863d305f1bc78f729212537e0cd9852b83612232",
    ),
    "animal013-run-v2": (
        "enemies/sheets/872f39d8a625408d8306.png",
        "de0506967707a3fbc84148152da8c12636a411b44e54d0db30b2d736168fc257",
    ),
    "animal013-death-v2": (
        "enemies/sheets/f76ea24e103c9f779c6c.png",
        "df04774211f3f33c147f5718502aca1af620d6b4cc47db2cb2eb4bbf422856b2",
    ),
    "animal015-attack-v2": (
        "enemies/sheets/859c0b91ba83ce4fff53.png",
        "e14d61cc7ccbc51105a650bb7c76fb95ae7388372ee303f6be3a5694062a1eaf",
    ),
    "animal015-stand-v2": (
        "enemies/sheets/e496f511a0e97f19329d.png",
        "a8c3acec53199b5e41badf637f68f8403d849a2ddcca0270cf4a5f49b70d5763",
    ),
    "animal015-run-v2": (
        "enemies/sheets/31dc4bb64e1cfc68d00a.png",
        "6413f2b3d5a36bac1a41f738b9725bde456c4b817609ff10032ac934e127feac",
    ),
    "animal015-death-v2": (
        "enemies/sheets/ec045a582512962bcd83.png",
        "9c321fbf20b844bb5aca67383a23ad94cb1feefb080f8b773e992c544fea9ba3",
    ),
    "animal016-attack-v2": (
        "enemies/sheets/ca72cb5e929743b2b980.png",
        "2d91e3c46722277ef1d9f5f726c058a00bb586dd5b1056eecdf8aac2414fbc17",
    ),
    "animal016-run-v2-with-original-directions": (
        "enemies/sheets/f1c6696dd71c94e2ea2b.png",
        "10941cdeff2c4a16cf36d04f2689e143fe34a0358de3175540d862ee86f72b9d",
    ),
    "animal016-stand-v2-with-original-direction": (
        "enemies/sheets/0c25c6cf6084b5f8a1ff.png",
        "aa3a0cb0a0c290742f8df5a2f4907de6442c1e90f19fb79d31f251481bf6cba2",
    ),
    "animal016-death-v2-with-original-directions": (
        "enemies/sheets/21869c1dc8695193a477.png",
        "8d9e2294b2577bfe449ac3f8b3184cbbacf8d19a7be865db5be7533322e1e2a0",
    ),
    "animal017-attack-v2": (
        "enemies/sheets/84759daf0bc65a5edd55.png",
        "ffec9aa8131a173de1bb087e33da63670eab4e3da5d5b760caef7b4799f05b7b",
    ),
    "animal017-death-v2-with-original-directions": (
        "enemies/sheets/f7e2fd2ee94bc989eff7.png",
        "800f3e93e2d9675d6e8c9f97c01694762c5cf6366c7d9f94ebd58c0827ced3c9",
    ),
    "animal017-stand-v2-with-original-direction": (
        "enemies/sheets/769a8cc8222c1badba7e.png",
        "72651f9a42cf71c0398d9afa0801912ccc0bf7dc6dc33a789f11634a011ddeae",
    ),
    "animal017-run-v2": (
        "enemies/sheets/a5d5f15afd089d1ffc3b.png",
        "e9820a8cb53882cea0c9a4861b1bd872014e6a193b4dec498abb48ce71f1a50d",
    ),
    "animal018-attack-v2-with-original-direction": (
        "enemies/sheets/dd8d8ba9c6ce98fbffd2.png",
        "842587130bf33c455dd07072e968b07dfb77de090d3b0862eb04776a2d128a99",
    ),
    "animal018-stand-v2": (
        "enemies/sheets/9b3ee52e0f4193850478.png",
        "9ccd2b9fa3b3cd017f00d75b005d397700435cf86322b0789b26a95f3a21563f",
    ),
    "animal018-run-v2-with-original-direction": (
        "enemies/sheets/4fc5160c7d3c2ef9e2e2.png",
        "9865dbecf6bf36cf25ef5c6f27647431a03296d23cae6d4ba4f4771085bde9da",
    ),
    "animal018-death-v2": (
        "enemies/sheets/7465ca235b9569fb9437.png",
        "ae2d2346d936b4c4d7ead879b82da0eb40cf386ae2df245ea31c2ae547a12640",
    ),
    "animal019-attack-v2-with-original-directions": (
        "enemies/sheets/5cc2904cb4d1c60180e3.png",
        "84c56edcec42ec66dc6035d885c27f3791aa75715526d717ecc13e40040c4999",
    ),
    "animal019-stand-v2-with-original-direction": (
        "enemies/sheets/33340b12c4428172a9f8.png",
        "c1535d1a75e36f1e8ec4b6040457278f3bc648a48ec20eb5474dbf5e657a6201",
    ),
    "animal019-run-v2": (
        "enemies/sheets/2d02aa48e4df4e987680.png",
        "b9efb4276994b94b0b71be8c80d7fc348db7028aea1b4f760f2c7a91313acadc",
    ),
    "animal019-death-v2": (
        "enemies/sheets/e37c7c45de5aff776230.png",
        "75e44a7cab42e0dd654d15e3b258c7a6f6c77f9228b5dfba1b7b4df1184aabf2",
    ),
    "animal021-attack-v2-with-original-directions": (
        "enemies/sheets/5f80e15219ffca3535f9.png",
        "a8af462d090bd5f2ec0c1e083d43e3820e96ca6939c1a69d2ef48e094d500114",
    ),
    "animal021-death-v2-with-original-directions": (
        "enemies/sheets/f9e16b1725ae05e2146b.png",
        "9fae256cee542c9dade50be857ac1a22cb1ff17731aae1e77195597bdd568d1c",
    ),
    "animal021-stand-v2-with-original-directions": (
        "enemies/sheets/221aa3b0762c2cd20e85.png",
        "d90c53befa7764d34b6e24209a3b449de7a03a0d42f78b904f9e9cb1fca8dbbb",
    ),
    "animal022-attack-v2": (
        "enemies/sheets/3ce183ce0af1b595eef0.png",
        "33f80a97210afca04a6255cc220ea1b189f437e06a6e02002775ab05e6c34878",
    ),
    "animal022-stand-v2-with-original-directions": (
        "enemies/sheets/10a1ac91721d17aac8ee.png",
        "d150f2ab4ebd437897b527f496f881336fe7512cf2b0cdadd4cd30069f66e37f",
    ),
    "animal022-run-v2-with-original-directions": (
        "enemies/sheets/c2b91d9266555578aac7.png",
        "49afda01dfb5276753fe0c74bb9033dd6a3d04626fc0f352bcfce52d0c2c8217",
    ),
    "animal022-death-v2": (
        "enemies/sheets/9bba2fa20f48676a0592.png",
        "062464eb3e10b55521489146d82883e58dd52a4ff821a338c7559ac3a4cf6536",
    ),
    "animal024-attack-v2": (
        "enemies/sheets/70c7f95f503ace7bf286.png",
        "994b9b05dbc26c65ee3485fd7248abd43617c60943fb76aac2afa328242a04ea",
    ),
    "animal024-stand-v2-with-original-directions": (
        "enemies/sheets/cc5bb9f0f2297711db25.png",
        "a059d9eed3a275cc48ef451ebeb27ce01555d5b094d00e52fade153aad6a68c3",
    ),
    "animal024-run-v2-with-original-directions": (
        "enemies/sheets/30ee5619da9ce0419606.png",
        "b749d68e6370ceaf977344ca52f062d0ed80d12135965a1ac8fbf0617e51607c",
    ),
    "animal024-death-v2": (
        "enemies/sheets/1484233601d9fd887fb8.png",
        "ef84ad3b1f1ae222d7e7ed48024f06fd4136c99b2f0bacd9d8fdfca3ecceb2b4",
    ),
    "animal025-attack-v2-with-original-direction": (
        "enemies/sheets/d7b59533fbbcc2d6b7fa.png",
        "42785d1ad48bc911c839ef00b8c4dd1e95d356c58c2fd16e8d2ef2510f90ad16",
    ),
    "animal025-stand-v2": (
        "enemies/sheets/6303fb358e3fd3ad7769.png",
        "a466205f5be5ab686f4ee5f7d5b1d3f2611c22491b11d82d7f08522b03c2d5c2",
    ),
    "animal025-run-v2": (
        "enemies/sheets/3fa666c76fbca60e8338.png",
        "343d5f5f839cf07ad9f302ec49fda9a5083eb4eeefeb24ad47a18e902b8eff82",
    ),
    "animal025-death-v2": (
        "enemies/sheets/416dfb807e71226729d6.png",
        "c8f18b52b0ff68dcd2e67768f6b29018b944b65d65de834fc6a497d08153a817",
    ),
    "animal026-attack-v2": (
        "enemies/sheets/f0cea57e3092f3964bc8.png",
        "f88587f217b0f9dd9c2d628f4e666adb535776b4e87e2d2943b0ec079344761a",
    ),
    "animal026-stand-v2": (
        "enemies/sheets/7dd04e15e967a3a5fd27.png",
        "d1824d249d4ab55f4a01d4bf1fc8b1b84e7355d4ede55f968944956ee4d77d0a",
    ),
    "animal026-run-v2": (
        "enemies/sheets/7288389976b3886e3153.png",
        "81b7fe4080277f8c640ee26bd837895f004e7e69394f9189ae368e332cca9b3e",
    ),
    "animal026-death-v2": (
        "enemies/sheets/64a83bb0e89f89ab800e.png",
        "17aeed644abfcedbd48667e25fd67751ff3f0a9a3464653d6206240872072201",
    ),
    "animal027-attack-v2": (
        "enemies/sheets/3d10318f96082f7ff9bc.png",
        "a500a3093d34409e28550eab6adc964dd225eed862f1a17b61537330f1781cbe",
    ),
    "animal027-stand-v2": (
        "enemies/sheets/327cc54c20c51cbd703e.png",
        "ee4babb12d04e5de5247194b8756b2402b1af68a052e5ce6a8936eec72067ce3",
    ),
    "animal027-death-v2": (
        "enemies/sheets/88eddac7ecb2234c1977.png",
        "62b9b885507e478031f9260f603ed24e5aba10cc4917ac8552bf7a776b45447e",
    ),
    "animal028-stand-v2": (
        "enemies/sheets/464ee24c0dd35580e0c7.png",
        "d646825bc28b905249e052b133bfd040488d59286b84abc7419cdb494a2d9c1b",
    ),
    "animal028-run-v2": (
        "enemies/sheets/589a1335183512ff9f1f.png",
        "2c485546dda1048f075f079de44d754d055a17d5db950e6ef4ce49042ca1c772",
    ),
    "animal028-attack-v2": (
        "enemies/sheets/c728cf6b1211db808a55.png",
        "29fa9d6b5ec7f66097ba7d4f923405257cb4242e44e58679b848c43c9c6d3b98",
    ),
    "animal028-death-v2": (
        "enemies/sheets/2805e44f2ba16720e504.png",
        "5e65fe1bfa15c67cb116e77caa2eb72e3b4577db5c501eb3e0ba7e8e5b993647",
    ),
    "animal029-stand-v2": (
        "enemies/sheets/95f39ed654ef0de1498f.png",
        "3c2e5919c5b43e3cd57abd1008cd0d8ce0e027bdc7b0616182544f2a39637733",
    ),
    "animal029-run-v2": (
        "enemies/sheets/bf9ba2b6f8b189c6b927.png",
        "443ee6488e8de8efe03850908cea6242162a89925c91fef3054a6ed5773eb659",
    ),
    "animal029-attack-v2": (
        "enemies/sheets/7ed160ce151a180ba6a4.png",
        "be0c98f83134707396346b6b071573fca664b43e9fb2d31931ea6a6c9176024b",
    ),
    "animal029-death-v2": (
        "enemies/sheets/bdd31c43a55eda6fb253.png",
        "08f9abc9563357a90c7607b34c5c6f08848b0695b18372b9ad1dc9d839c49586",
    ),
    "animal030-attack-v2": (
        "enemies/sheets/a5e1094c66f2c419eab0.png",
        "a187e1233d4a1a7ce8616443840c5428d56380b17a9f0f1a8d7eeac521c3f163",
    ),
    "animal030-stand-v2-with-original-direction": (
        "enemies/sheets/c7dd362c9e432c45f41d.png",
        "7f14001b6f1658ad3641b8e9e7ccc6777ea8b5b403a2b0e5a66d93191f8343a6",
    ),
    "animal030-run-v2": (
        "enemies/sheets/a008995741380be0794a.png",
        "20ce0314d6f88996abb62184dc3a97550a14cbe6d00e27acdcb989f58881d034",
    ),
    "animal030-death-v2": (
        "enemies/sheets/3cbc33f831c4c8c4a283.png",
        "1ea7baa9c7003ee17892c41d4caa8f3bb50005051adc53aeef5ed73316916f8f",
    ),
    "animal031-attack-v2": (
        "enemies/sheets/4ded1768a73344eee89e.png",
        "55c1350a40a15b64cd3a9d72bfd1424f30a13faa45f0f2359d70dfc47604b1b3",
    ),
    "animal032-attack-v2": (
        "enemies/sheets/53cf1614bedc365261dc.png",
        "f3ba95c80357323cc3c0a7197821b3079ab1dee6d8ead2f338acce76f5748a16",
    ),
    "animal032-stand-v2": (
        "enemies/sheets/d334e7bffe6302c3b859.png",
        "75ac9dcc0eb494d012200aeb7e935b059c088d299c01c7d7cb0e7ad8346fa201",
    ),
    "animal032-death-v2": (
        "enemies/sheets/06b43bdc6eb0b32706ce.png",
        "43b0223eb68e0e348975c6ac1ab494aef59a2b84936c808ce487d7b7c33b1040",
    ),
    "animal033-attack-v2": (
        "enemies/sheets/f54b5cf2af925cd166b7.png",
        "452b822546a5dddc97f79101c01d0c1c5e0b3c546143262799cb588f31f69cb8",
    ),
    "animal033-death-v2": (
        "enemies/sheets/03b8dbd56d83dff7e241.png",
        "b9a1771adb6a867510478714f0b616a1e8edfc522c761a854ce60e04f41cd181",
    ),
    "animal033-run-v2": (
        "enemies/sheets/ee3ace192bc9fcf30c3f.png",
        "95a1515f7d2cb5fd51f2fbe7db9214f1496d082f5abc1b7c40e41ed4fc12e823",
    ),
    "animal034-attack-v2": (
        "enemies/sheets/a01ab08fd7fec7538ada.png",
        "63e391cdbb4d1f183e78eecd3e690fcdce43bc9be43c43e78c7bb615dcdc57ce",
    ),
    "animal034-stand-v2": (
        "enemies/sheets/410f4ecbe778b3b09162.png",
        "1624437eeefe98eb3038015ab5452212b8065c1c70301432fbae26822425b297",
    ),
    "animal034-run-v2": (
        "enemies/sheets/c781c084ff8658052a84.png",
        "45ea31394b6e20ca4be2b9681da61609ed170672db3cd8c4b38a9b0f84699177",
    ),
    "animal035-attack-v2": (
        "enemies/sheets/3e3471c4ea82030af757.png",
        "428a9da4a60cb45abbe772a1696f458bf0c258bee4c5eff0d23e8dd317a18247",
    ),
    "animal035-stand-v2": (
        "enemies/sheets/3dddb165a78e61653db1.png",
        "b0dd8b8c6c92f82cc8b63980a3bfc4294206da43fce8cc81dd276018f5445fc4",
    ),
    "animal035-run-v2": (
        "enemies/sheets/6809c55f535e8c051062.png",
        "23059f03e6964a7cd5f6a9f3cd654ffedb6e1db82b6780a4bcae646e5cec17e2",
    ),
    "animal035-death-v2": (
        "enemies/sheets/d5c3ea899a8ee2e1df3b.png",
        "59518c70bd4df22e4ff74e71cdd550959f12cf548029b1331ac9596f19a10a09",
    ),
    "animal036-attack-v2": (
        "enemies/sheets/45a62d35cd2cbc1d31e5.png",
        "83cfcb0690b3e6de30a65c8b5d4516923cf676e11840bbeae1942cd18e18089d",
    ),
    "animal036-run-v2": (
        "enemies/sheets/54fd562dbb929576168a.png",
        "fb77073a6ed98831fc8aa1e5d40ae7210931dd04cfcb7bceebc2513f3b949102",
    ),
    "animal036-death-v2": (
        "enemies/sheets/a0230b2c0c6d4e920845.png",
        "008376eec6197502dcf8d5ad9e3bed6cf4782b609a30171fc01d7e59ca0e26bf",
    ),
    "animal037-attack-v2": (
        "enemies/sheets/e3878cbe12bb36d951aa.png",
        "17eb503e292bfcac81d8dde3658e6a9c5228852a159fe20dc97684190d69a370",
    ),
    "animal037-stand-v2": (
        "enemies/sheets/119a6082026ca6f3c3df.png",
        "aba920ecf8443e37a3ee4e288ea24ffdd7933a8a4764b69158dbe53d3b1908fd",
    ),
    "animal037-death-v2": (
        "enemies/sheets/975be3bb82eced39105f.png",
        "ff961f3cedec3598b799c104b11d5e6131eae7ebfa301cb690df3c2f4b8dffbe",
    ),
    "animal038-run-v2": (
        "enemies/sheets/40d333436c888b3c6214.png",
        "65a1f3aa19ab8d0db6c7ed90a7300762b5d77a266f554e484a1a93f54a892cbb",
    ),
    "animal038-attack-v2": (
        "enemies/sheets/fda24c80e27c2a9b3ef7.png",
        "6711775d9bb6587e91480a59d1b1ee3cb100d83cc89de0a7d35aa916fbb894dd",
    ),
    "animal038-stand-v2-with-original-direction": (
        "enemies/sheets/f8c589a9f6a495b683a5.png",
        "098a7b6757970b2b559297c5a30d9b5461aa3050084feed60f03ef1eda5da173",
    ),
    "animal038-death-v2": (
        "enemies/sheets/4ecf87c9d2a82fb35a5b.png",
        "e7e289a23fdde8a7c27304e16dd58c8d8b3bd15eab649906a5fa0f085f87cf7c",
    ),
    "animal039-run-v2": (
        "enemies/sheets/bc700f58d01810351013.png",
        "cec4d0cca210a414182b83c19de345c8b00eb61356753cf98c628473f7797ed8",
    ),
    "animal039-stand-v2": (
        "enemies/sheets/1d1f899438a38cafd945.png",
        "f781ae1a9be613a730c6d681f754567b4b518e6b3fada14a52c2a99fa9c767a5",
    ),
    "animal039-attack-v2": (
        "enemies/sheets/039c2bcf7dd5ee784b58.png",
        "918f03de7d291fc0c0617dfcda2ca9490b7163d089378f88de7dbe6ff1a4a81a",
    ),
    "animal039-death-v2": (
        "enemies/sheets/819625485629e987109e.png",
        "d0a03ed576c9655c070f7b3536150509b09cd8fd8c5785791016f5b09572ec39",
    ),
    "animal040-run-v2": (
        "enemies/sheets/bddcdcbaedb035854a51.png",
        "72179edc62354862550349761ca18012598648499d31e789b8aea49a567c916c",
    ),
    "animal040-stand-v2": (
        "enemies/sheets/34225b7a75fa4ce2b618.png",
        "dab23d764731ec261146ca613fb67b7cec14241bb03ce8e4cafda2f99f2bef6c",
    ),
    "animal040-attack-v2": (
        "enemies/sheets/338a18e19183b7ae7628.png",
        "c5f496e8facc0a6b8958e1534b62eb4666641da479cf14daf4fe52a2850ebd62",
    ),
    "animal041-stand-v2": (
        "enemies/sheets/8edd98a73ab492718761.png",
        "ddb815ad8716c1da8bf216fd5aa4e11ef3ae433a204068d2a9603b9a836c7e38",
    ),
    "animal041-run-v2": (
        "enemies/sheets/bc8eb3c721ee95cdacb2.png",
        "ddb815ad8716c1da8bf216fd5aa4e11ef3ae433a204068d2a9603b9a836c7e38",
    ),
    "animal041-death-v2": (
        "enemies/sheets/918bef5c70b078e4aa90.png",
        "94c53505ca5457e022cc7706067de59e81d5ed51064afd54a1581cc37f99ba30",
    ),
    "animal042-attack-v2": (
        "enemies/sheets/39b95bf524ce33c81ca9.png",
        "c02da3e270f4eabbb99a3f64600529ae3c2371336b16e828a36bf032b390850f",
    ),
    "animal031-stand-v2": (
        "enemies/sheets/a319e761c28a91006615.png",
        "2a35bdd83ea47af0ef3d2342dc185f4fc1d6b916f9a7585a170a2ed81d22986c",
    ),
    "animal031-run-v2": (
        "enemies/sheets/ab0689223bd1448d0469.png",
        "1e012deb7f1694e27c9086188f443ba348fe20213d9ac1619e1a1e0e4322afe2",
    ),
    "animal031-death-v2": (
        "enemies/sheets/c2e66a853830e20e8fee.png",
        "0c22a77e9393b7acc4d35a9f721c54cda80ebecb51a22cfeb060d3610af64549",
    ),
    "monster001-stand-v2": (
        "enemies/sheets/c78b02ba6aabaafb64b9.png",
        "50ec7ce963c6ba761b8605b2713aa084ec5cc9923b649dc792202320028a00f5",
    ),
    "monster001-run-v2": (
        "enemies/sheets/431a628af850cc231516.png",
        "ab3f1b9ead9f4894a2b08df78b83d8ce2ffe2829eb73b581b46b5d1b282eeccd",
    ),
    "monster001-attack-v2": (
        "enemies/sheets/4bbc81eaab598211859f.png",
        "a32ff91452c2e856bc1d78cef56e18bb52956edad80721913e1076897b1dc378",
    ),
    "monster001-death-v2-with-original-direction": (
        "enemies/sheets/a09a1d262b6a831c355d.png",
        "05e861a187dd65d6272bc11ecfb11eae5fc737b2a537c4e495967ea595e5370b",
    ),
    "monster002-stand-v2": (
        "enemies/sheets/45329403a06a726e9946.png",
        "6403a4ac9650dddf254ec0563ae3fe9a0d5b29c7c4b5bd1f69ea3fa19afa0c3b",
    ),
    "monster002-run-v2": (
        "enemies/sheets/1e1ba4c13355d58fc61a.png",
        "1ac5a038af97ff37e3b70828b9334d95aeaa39aaf19c50c97f844f668f03cecb",
    ),
    "monster002-attack-v2": (
        "enemies/sheets/45f4491e81b70cfb2446.png",
        "6752c0db666709fb1885bfc93c9eb9d1e80dd24d9d5fb87673fc20d5cbe14be5",
    ),
    "monster002-death-v2": (
        "enemies/sheets/c48993bed13e6468c322.png",
        "d6f0cf7d38ce31d6bac6adfd67f00e54e1b2e0dc5e4cfe32701cdaf26f42eb8f",
    ),
    "monster003-stand-v2": (
        "enemies/sheets/d16ada2c05dfb8b116cd.png",
        "b481f19552bcca23faa3ef84b14f6e5520e8c20dfc1981884bef67d57b059a59",
    ),
    "monster003-run-v2": (
        "enemies/sheets/40f7bb178d2d7ab2d68b.png",
        "8229a1f6885ddbce305165198a6d45a7b8fc1743599d51e5c0a1bdca22e2ff40",
    ),
    "monster003-attack-v2": (
        "enemies/sheets/b80431fc429ef1c26776.png",
        "0f5c43ebb1a4935ab9d3d2fc32ead8588c4e261de8e9de679d0872b7053b5249",
    ),
    "monster004-attack-v2": (
        "enemies/sheets/0bca9de4d2f017d51465.png",
        "fd4bc354b4f54a84fef0bc9a5ff6ec9c0e21a1af737f0e1b4c1074ca5f0abc52",
    ),
    "monster003-death-v2-with-original-direction": (
        "enemies/sheets/4a4432bb0e5ab28ccbd7.png",
        "f44a02efee2dc10442e2289eb82661e5f09dbea45c9b970b6bedf8dde9469a41",
    ),
    "npc001-stand-v2": (
        "enemies/sheets/9a2f53ca96ddf9124b79.png",
        "fa422b2b4d441ae02b259bb2ef08275af05cd953f9ee8ccb73901b0e038fda6f",
    ),
    "npc001-run-v2": (
        "enemies/sheets/130babffda3b8a8f6d1b.png",
        "2f2fcb1e37b1c4b3952772056935e0c4e2a3924c4b09dc40ecb6b87b742e7c55",
    ),
    "npc001-death-v2": (
        "enemies/sheets/221b5422f8093d6b9bb7.png",
        "527e1c6e65a2de7926289ea4dff58387e5b61b6132bd46825629c09a5ccdcc3d",
    ),
    "npc002-stand-v2": (
        "enemies/sheets/01d700475be209c7069c.png",
        "1947fb38ddebb6ef4fdf7576236d5ffbc9473ff347b2ecea94928614fc6b0fe9",
    ),
    "npc002-run-v2": (
        "enemies/sheets/7fb263116af2c55e2b25.png",
        "6319cf0eceefcf95b4eae7b118b967135572346a5180ce09a9142bfbba7ee96c",
    ),
    "npc002-attack-v2-with-original-direction": (
        "enemies/sheets/f41b510058d946016687.png",
        "f1a077e3ccfa7abb711ce8ab796c084b6c8a02d19c8d95d7d2a3a252fddcc95d",
    ),
    "npc002-death-v2": (
        "enemies/sheets/97a5ebcfd9c1a151c9b7.png",
        "22231bf50d43adf9a99790d1aa19bd860ba0b7267a44d9df3d558ae0965c7945",
    ),
    "npc003-attack-v2": (
        "enemies/sheets/a23692130618079c8b9f.png",
        "b3da10eec6ea34dde00d864675a8b9b8b6c772fbfc492d15273732373ce50c7f",
    ),
    "npc003-stand-v2": (
        "enemies/sheets/e396509791f959a97169.png",
        "3c823afa068c2547b8bc43b67a6e6ab694c3fb639b294dd5841bb1e4ad063b4f",
    ),
    "npc003-run-v2": (
        "enemies/sheets/f51466f3b8acaebff19b.png",
        "1d14410892a0614730e98c88cb6f8b77c769306c5588aa38713f6b3d7a796603",
    ),
    "npc003-death-v2": (
        "enemies/sheets/bed66472923c97d05ce9.png",
        "689946aa69668dea1ab2e6666a8e9428787dc4b7512a20b6962669990196d6f2",
    ),
    "npc004-attack-v2": (
        "enemies/sheets/8949c3f5c6ba79161ae3.png",
        "a17d460a9a772c725fc2e4ed52eb935284b65b54dd60d2648977312cd3de644b",
    ),
    "npc004-stand-v2": (
        "enemies/sheets/36ab5052a8389cbcb4fd.png",
        "86ebb28702c3a5ecfb1ec852bc2f693dde43c26215e69bb9c391203a56f0a7a3",
    ),
    "npc004-run-v2": (
        "enemies/sheets/eba0baf648ce0dfe3751.png",
        "a003450d0bc6a735c9952be1ab83de12a6bdcdb3d66d824339daf2440d0fcaab",
    ),
    "npc004-death-v2": (
        "enemies/sheets/91a3f4d2ecf1b79feb00.png",
        "148ebd50fac377ff4692b8fa04e47439df7b8f88af2c41e62ed9965aea96dd71",
    ),
    "animal123-attack-original": (
        "enemies/sheets/efd2ec4e4c1ddb804d50.png",
        "b1faac8a99273e95a5dbb341ee2ac2698b1aa439cc52fbcc05c0d141bdc226e7",
    ),
}


def new_account_id() -> str:
    return f"as{uuid.uuid4().int % 100_000_000:08d}"


def register_warrior(browser: GameBrowser, account: str) -> None:
    # Arrange: create a source 武士/释家 character through the real account UI.
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "playpass")):
        browser.click("session.login." + field)
        for character in value:
            browser.pw("press", character)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.warrior-female")
    browser.click("session.character-create.name")
    for character in "As" + account[2:]:
        browser.pw("press", character)

    # Act: create and enter the authoritative world.
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")

    # Assert: all later asset checks require a rendered map, player and actor set.
    browser.ready()


def fetch_hash(browser: GameBrowser, url: str) -> dict:
    browser_observation = browser.ev(
        "(async()=>{const response=await fetch("
        + json.dumps(url)
        + ");const bytes=await response.arrayBuffer();"
        "return {url:response.url,status:response.status,content_type:response.headers.get('content-type'),"
        "cache_control:response.headers.get('cache-control'),bytes:bytes.byteLength};})()"
    )
    with urlopen(url, timeout=30) as response:
        payload = response.read()
        direct_observation = {
            "status": response.status,
            "content_type": response.headers.get_content_type(),
            "cache_control": response.headers.get("cache-control"),
            "sha256": hashlib.sha256(payload).hexdigest(),
            "bytes": len(payload),
        }
    assert browser_observation["status"] == direct_observation["status"]
    assert browser_observation["bytes"] == direct_observation["bytes"]
    assert browser_observation["cache_control"] == direct_observation["cache_control"]
    return {"browser": browser_observation, **direct_observation}


def wait_for_entity_snapshot(
    browser: GameBrowser, condition: str, initial_command: str | None = None
) -> dict:
    """Capture an entity, optionally starting its short-lived action in this eval."""
    return browser.ev(
        "new Promise((resolve,reject)=>{"
        "const started=performance.now(),deadline=started+45000;"
        "let finished=false,frame=null,pollTimer=null,deadlineTimer=null,last=null;"
        "const cleanup=()=>{clearTimeout(deadlineTimer);clearTimeout(pollTimer);"
        "if(frame!==null)cancelAnimationFrame(frame);};"
        "const fail=error=>{if(finished)return;finished=true;cleanup();reject(error);};"
        "const succeed=t=>{if(finished)return;finished=true;cleanup();resolve(t);};"
        "const timeout=()=>fail(new Error('entity snapshot timeout after 45000ms: '+"
        "JSON.stringify({condition:"
        + json.dumps(condition)
        + ",elapsed_ms:Math.round(performance.now()-started),last})));"
        "const schedule=()=>{frame=requestAnimationFrame(()=>{frame=null;"
        "if(pollTimer!==null){clearTimeout(pollTimer);pollTimer=null;}poll();});"
        "pollTimer=setTimeout(()=>{pollTimer=null;"
        "if(frame!==null){cancelAnimationFrame(frame);frame=null;}poll();},50);};"
        "const poll=()=>{if(finished)return;try{"
        "const render=JSON.parse(window.xlqy_render());"
        "const t=render.entities.find(e=>e.id==="
        + json.dumps(NPC001_TARGET_ID)
        + ");last={target:t??null,entity_count:render.entities.length,"
        "player_action:render.player?.action??null};"
        "if(performance.now()>=deadline)return timeout();"
        "if(t&&(" + condition + "))return succeed(t);schedule();"
        "}catch(error){fail(error);}};"
        "deadlineTimer=setTimeout(timeout,45000);"
        + (
            "window.xlqy_cmd(" + json.dumps(initial_command) + ");"
            if initial_command is not None
            else ""
        )
        + "poll();})"
    )


ANIMAL025_ATTACK_TRACE_FIELDS = [
    "ms",
    "phase",
    "wolf_action",
    "wolf_state",
    "wolf_hp",
    "wolf_hp_max",
    "wolf_world_x",
    "wolf_world_y",
    "wolf_authoritative_x",
    "wolf_authoritative_y",
    "wolf_visual_x",
    "wolf_visual_y",
    "wolf_direction",
    "wolf_frame",
    "wolf_sheet",
    "pet_action",
    "pet_state",
    "pet_hp",
    "pet_hp_max",
    "pet_world_x",
    "pet_world_y",
    "pet_authoritative_x",
    "pet_authoritative_y",
    "pet_visual_x",
    "pet_visual_y",
    "pet_direction",
    "pet_frame",
    "pet_sheet",
    "player_x",
    "player_y",
    "player_hp",
    "last_action_seq",
]


def arm_animal025_attack_trace_js(token: str) -> str:
    """Observe natural AI continuously across later Pwright calls (45s max)."""
    source = r"""(()=>{
const previous=window.__xlqy_animal025_attack_trace;
if(previous&&!previous.done)throw new Error('animal025 attack trace already active');
const started=performance.now();let deadline=started+45000;
const fields=__FIELDS__,token=__TOKEN__,targetId=__TARGET_ID__;
const expectedName=__EXPECTED_NAME__,expectedSheet=__EXPECTED_SHEET__;
let frame=null,timer=null,deadlineTimer=null,lastSample=-Infinity;
const state={token,started_at_ms:started,phase:'before-ground-click',
  ground_click_ms:null,post_click_deadline_armed:false,fields,samples:[],events:[],
  done:false,reason:null,elapsed_ms:0,matched_target:null,
  observed_any_attack:false,error:null};
const elapsed=()=>Math.round(performance.now()-started);
const finish=reason=>{if(state.done)return;state.done=true;state.reason=reason;
  state.elapsed_ms=elapsed();clearTimeout(timer);clearTimeout(deadlineTimer);
  if(frame!==null)cancelAnimationFrame(frame);frame=null;timer=null;};
const details=e=>{if(!e)return null;const intent=e.render_intent||{};
  const url=intent.requested_url||'';
  return {action:intent.action||e.action||null,state:intent.state??e.state??null,
    hp:e.source_hp??e.hp??null,hp_max:e.hp_max??null,
    world_x:e.world_x??null,world_y:e.world_y??null,
    authoritative_x:e.authoritative_world_x??null,
    authoritative_y:e.authoritative_world_y??null,
    visual_x:intent.world_position?.[0]??null,
    visual_y:intent.world_position?.[1]??null,
    direction:intent.direction??null,
    frame:Number(url.match(/[?&]f=(\d+)/)?.[1]??-1),
    sheet:url.match(/\/sprite\/([^?]+)/)?.[1]??null};};
const schedule=()=>{if(state.done)return;
  frame=requestAnimationFrame(()=>{frame=null;if(timer!==null){clearTimeout(timer);timer=null;}poll();});
  timer=setTimeout(()=>{timer=null;if(frame!==null){cancelAnimationFrame(frame);frame=null;}poll();},50);};
const poll=()=>{if(state.done)return;const now=performance.now();
  if(now>=deadline){finish('timeout');return;}
  if(now-lastSample<15){schedule();return;}lastSample=now;
  try{const render=JSON.parse(window.xlqy_render());
    const wolf=render.entities.find(e=>e.id===targetId)??null;
    const pet=render.entities.find(e=>e.kind==='pet'&&e.name==='雪刃虎')??null;
    const w=details(wolf),p=details(pet),player=render.player||{};
    const row=[elapsed(),state.phase,w?.action??null,w?.state??null,
      w?.hp??null,w?.hp_max??null,w?.world_x??null,w?.world_y??null,
      w?.authoritative_x??null,w?.authoritative_y??null,
      w?.visual_x??null,w?.visual_y??null,w?.direction??null,
      w?.frame??null,w?.sheet??null,p?.action??null,p?.state??null,
      p?.hp??null,p?.hp_max??null,p?.world_x??null,p?.world_y??null,
      p?.authoritative_x??null,p?.authoritative_y??null,
      p?.visual_x??null,p?.visual_y??null,p?.direction??null,
      p?.frame??null,p?.sheet??null,player.confirmed?.[0]??null,
      player.confirmed?.[1]??null,player.source_life??null,
      render.last_action_seq??null];
    const prior=state.samples.at(-1);state.samples.push(row);
    if(!prior||prior[2]!==row[2]||prior[15]!==row[15]
        ||prior[4]!==row[4]||prior[17]!==row[17]
        ||prior[31]!==row[31]){
      state.events.push({ms:row[0],phase:state.phase,wolf_action:row[2],
        pet_action:row[15],wolf_hp:row[4],pet_hp:row[17],
        last_action_seq:row[31],last_action:render.last_action??null});}
    if(w?.action==='攻击')state.observed_any_attack=true;
    if(wolf?.name===expectedName&&wolf.source_hp>0&&
       wolf.render_intent?.action==='攻击'&&
       wolf.render_intent.requested_url.includes('/sprite/'+expectedSheet+'?')){
      state.matched_target=wolf;finish('matched');return;}
    if(state.samples.length>=5000){finish('sample-limit');return;}
    schedule();
  }catch(error){state.error=String(error);finish('render-error');}};
state.dispose=()=>finish('disposed');
state.restart_deadline_after_ground_click=()=>{if(state.done)return;
  deadline=performance.now()+45000;state.post_click_deadline_armed=true;
  clearTimeout(deadlineTimer);
  deadlineTimer=setTimeout(()=>finish('timeout'),45000);};
window.__xlqy_animal025_attack_trace=state;
deadlineTimer=setTimeout(()=>finish('timeout'),45000);
poll();return {token,armed:true,timeout_ms:45000,fields};})()"""
    return (
        source.replace("__FIELDS__", json.dumps(ANIMAL025_ATTACK_TRACE_FIELDS))
        .replace("__TOKEN__", json.dumps(token))
        .replace("__TARGET_ID__", json.dumps(NPC001_TARGET_ID))
        .replace("__EXPECTED_NAME__", json.dumps(ANIMAL025_NAME))
        .replace(
            "__EXPECTED_SHEET__",
            json.dumps(
                expected_sheet_id("animal025-attack-v2-with-original-direction")
            ),
        )
    )


def mark_animal025_ground_click_js(token: str) -> str:
    return (
        "(()=>{const t=window.__xlqy_animal025_attack_trace;"
        "if(!t||t.token!=="
        + json.dumps(token)
        + ")throw Error('animal025 trace missing after ground click');"
        "t.phase='after-ground-click';"
        "t.ground_click_ms=Math.round(performance.now()-t.started_at_ms);"
        "t.restart_deadline_after_ground_click();"
        "return {token:t.token,ground_click_ms:t.ground_click_ms,"
        "post_click_deadline_armed:t.post_click_deadline_armed,done:t.done};})()"
    )


def read_animal025_attack_trace_js(token: str) -> str:
    return (
        "(()=>{const t=window.__xlqy_animal025_attack_trace;"
        "if(!t||t.token!=="
        + json.dumps(token)
        + ")throw Error('animal025 attack trace missing');"
        "return {token:t.token,timeout_ms:45000,started_at_ms:t.started_at_ms,"
        "ground_click_ms:t.ground_click_ms,"
        "post_click_deadline_armed:t.post_click_deadline_armed,"
        "fields:t.fields,samples:t.samples,"
        "events:t.events,done:t.done,reason:t.reason,elapsed_ms:t.elapsed_ms,"
        "matched_target:t.matched_target,"
        "observed_any_attack:t.observed_any_attack,error:t.error};})()"
    )


def select_clear_ground_logical(
    entities: list[dict],
    preferred: tuple[int, int] = (120, 400),
    excluded: set[tuple[int, int]] | None = None,
) -> dict:
    """Choose ordinary ground outside the production 36px entity hit radius."""
    clearance = 48
    excluded = excluded or set()
    entity_points = [
        {
            "id": entity.get("id", ""),
            "name": entity.get("name", ""),
            "x": 400 + float(entity["screen_x"]),
            "y": 300 + float(entity["screen_y"]),
        }
        for entity in entities
        if isinstance(entity.get("screen_x"), (int, float))
        and isinstance(entity.get("screen_y"), (int, float))
    ]
    candidates = [preferred] + [
        (x, y)
        for y in range(140, 501, 40)
        for x in range(80, 721, 40)
        if (x, y) != preferred and not (x >= 600 and y <= 180)
    ]
    candidates.sort(
        key=lambda point: (
            (point[0] - preferred[0]) ** 2 + (point[1] - preferred[1]) ** 2
        )
    )
    for x, y in candidates:
        if (x, y) in excluded:
            continue
        nearest = min(
            entity_points,
            key=lambda entity: (x - entity["x"]) ** 2 + (y - entity["y"]) ** 2,
            default=None,
        )
        nearest_squared = (
            (x - nearest["x"]) ** 2 + (y - nearest["y"]) ** 2
            if nearest is not None
            else float("inf")
        )
        if nearest_squared > clearance**2:
            return {
                "logical": [x, y],
                "clearance": nearest_squared**0.5,
                "nearest_entity": nearest,
            }
    raise ValueError("no clear ground point outside the entity hit radius")


def approach_ground_preferred(entity: dict, step: float = 250.0) -> tuple[int, int]:
    """Choose a bounded source-plane point toward a rendered entity."""
    dx = float(entity["screen_x"])
    dy = float(entity["screen_y"])
    length = (dx * dx + dy * dy) ** 0.5
    if length == 0:
        raise ValueError("cannot derive an approach point from a zero vector")
    distance = min(step, max(0.0, length - 96.0))
    return (
        round(max(80.0, min(720.0, 400.0 + dx / length * distance))),
        round(max(80.0, min(520.0, 300.0 + dy / length * distance))),
    )


def source_open_fox_lane(player: dict, entities: list[dict], map_name: str) -> dict:
    """Find a real-click destination with an unobstructed source fox chase lane."""
    assert map_name == "杭州城", map_name
    obstacle_root = Path(__file__).resolve().parents[2] / "data/maps"
    catalogue = json.loads(
        (obstacle_root / "obstacles/catalogue.json").read_text(encoding="utf-8")
    )
    record = next(entry for entry in catalogue["maps"] if entry["name"] == map_name)
    assert record["client_server_match"] is True
    assert record["cell_width"] == 64 and record["cell_height"] == 32
    cells = (obstacle_root / record["file"]).read_bytes()
    assert len(cells) == record["byte_length"] == record["cols"] * record["rows"] * 2
    assert hashlib.sha256(cells).hexdigest() == record["sha256"]

    def passable(x: int, y: int) -> bool:
        col, row = x // 64, y // 32
        if x < 0 or y < 0 or col >= record["cols"] or row >= record["rows"]:
            return False
        offset = 2 * (row * record["cols"] + col)
        return cells[offset : offset + 2] == b"\0\0"

    def clear_segment(start: tuple[int, int], end: tuple[int, int]) -> bool:
        steps = max(1, (max(abs(end[0] - start[0]), abs(end[1] - start[1])) + 7) // 8)
        return all(
            passable(
                round(start[0] + (end[0] - start[0]) * index / steps),
                round(start[1] + (end[1] - start[1]) * index / steps),
            )
            for index in range(steps + 1)
        )

    origin = tuple(map(round, player["confirmed"]))
    candidates = sorted(
        (dx * dx + dy * dy, dx, dy)
        for dx in range(-256, 257, 32)
        for dy in range(-160, 161, 32)
        if 64 * 64 <= dx * dx + dy * dy
    )
    for _, dx, dy in candidates:
        logical = (400 + dx, 300 + dy)
        if not (80 <= logical[0] <= 720 and 140 <= logical[1] <= 500):
            continue
        if logical[0] >= 600 and logical[1] <= 180:
            continue
        destination = (origin[0] + dx, origin[1] + dy)
        # The same source .obs cells gate player movement and the preview
        # NPC's +384 X start. A clear straight corridor avoids the Hangzhou
        # wall detour that briefly exceeded its strict 400 X target-loss band.
        if not clear_segment(origin, destination) or not clear_segment(
            destination, (destination[0] + 384, destination[1])
        ):
            continue
        if select_clear_ground_logical(entities, logical)["logical"] != list(logical):
            continue
        return {
            "logical": list(logical),
            "destination": list(destination),
            "origin": list(origin),
            "map": map_name,
            "source_sha256": record["sha256"],
            "player_segment_passable": True,
            "fox_lane_passable": True,
        }
    raise AssertionError({"reason": "no source-passable fox lane", "origin": origin})


def expected_ground_navigation(
    predicted: list[float], logical: tuple[int, int] | list[int]
) -> list[float]:
    """Translate a logical pointer point through the production camera origin."""
    return [predicted[0] + logical[0] - 400, predicted[1] + logical[1] - 300]


def point_to_segment_distance(
    point: list[float], start: list[float], end: list[float]
) -> float:
    """Return the Euclidean distance from a point to a closed 2D segment."""
    dx = end[0] - start[0]
    dy = end[1] - start[1]
    length_squared = dx * dx + dy * dy
    if length_squared == 0:
        return ((point[0] - start[0]) ** 2 + (point[1] - start[1]) ** 2) ** 0.5
    projection = (
        (point[0] - start[0]) * dx + (point[1] - start[1]) * dy
    ) / length_squared
    projection = max(0.0, min(1.0, projection))
    closest = [start[0] + projection * dx, start[1] + projection * dy]
    return ((point[0] - closest[0]) ** 2 + (point[1] - closest[1]) ** 2) ** 0.5


def navigation_origin_tolerance(before: list[float], after: list[float]) -> float:
    """Allow one bounded source-motion interval beyond the sampled segment."""
    motion_span = ((after[0] - before[0]) ** 2 + (after[1] - before[1]) ** 2) ** 0.5
    return 32.0 + min(32.0, motion_span)


def navigation_origin_error(
    origin: list[float],
    predicted_before: list[float],
    predicted_after: list[float],
    confirmed_before: list[float],
    confirmed_after: list[float],
) -> float:
    """Bound a click-frame origin across prediction and server reconciliation."""
    segments = (
        (predicted_before, predicted_after),
        (confirmed_before, confirmed_after),
        (predicted_before, confirmed_before),
        (predicted_after, confirmed_after),
    )
    return min(point_to_segment_distance(origin, start, end) for start, end in segments)


def navigation_entity_clearance(
    navigation: list[float], entity_snapshots: list[list[dict]]
) -> float:
    """Measure a navigation point against all entities around the real click."""
    distances = [
        (
            (navigation[0] - entity["world_x"]) ** 2
            + (navigation[1] - entity["world_y"]) ** 2
        )
        ** 0.5
        for snapshot in entity_snapshots
        for entity in snapshot
        if isinstance(entity.get("world_x"), (int, float))
        and isinstance(entity.get("world_y"), (int, float))
    ]
    return min(distances, default=float("inf"))


def wait_for_ground_origin(browser: GameBrowser) -> None:
    """Bound ground selection to a stationary camera (GameBrowser.wait: 45s)."""
    browser.wait(GROUND_ORIGIN_SETTLED)


def arm_ground_click_js(token: str) -> str:
    """Capture this click's canvas pointerdown and navigation baseline."""
    return (
        "(()=>{const previous=window.__xlqy_ground_click_probe;"
        "if(previous?.dispose)previous.dispose();"
        "const r=JSON.parse(window.xlqy_render());"
        "const canvas=document.querySelector('#game');"
        "const c=canvas.getBoundingClientRect();"
        "const s=Math.min(c.width/800,c.height/600);"
        "const probe={token:" + json.dumps(token) + ",down:null,count:0,dispose:null};"
        "const onDown=event=>{if(event.target!==canvas||event.button!==0)return;"
        "probe.count++;if(probe.down!==null)return;"
        "probe.down={client_x:event.clientX,client_y:event.clientY,"
        "navigation_before:JSON.parse(window.xlqy_render()).player.last_navigation_request};};"
        "probe.dispose=()=>document.removeEventListener('pointerdown',onDown,true);"
        "document.addEventListener('pointerdown',onDown,true);"
        "window.__xlqy_ground_click_probe=probe;return {"
        "canvas:{left:c.left,top:c.top,width:c.width,height:c.height,scale:s},"
        "last_action_seq:r.last_action_seq,"
        "last_navigation_request:r.player.last_navigation_request,"
        "player_predicted:r.player.predicted,"
        "player_confirmed:r.player.confirmed,"
        "dialogue_nodes:r.ui_trace.nodes.filter(n=>"
        "n.visible&&n.id.startsWith('dialogue')),"
        "entities:r.entities.map(e=>({id:e.id,name:e.name,"
        "screen_x:e.screen_x,screen_y:e.screen_y,"
        "world_x:e.world_x,world_y:e.world_y}))};})()"
    )


def observe_ground_click_js(token: str, before_action_seq: int) -> str:
    """Allow interaction traces 150ms, and bound rAF with timers and 5s."""
    return (
        "new Promise((resolve,reject)=>{"
        "const probe=window.__xlqy_ground_click_probe;"
        "if(!probe||probe.token!=="
        + json.dumps(token)
        + ")return reject(new Error('ground click probe missing'));"
        "const started=performance.now(),deadline=started+5000;"
        "let finished=false,frame=null,pollTimer=null,deadlineTimer=null;"
        "const cleanup=()=>{clearTimeout(deadlineTimer);clearTimeout(pollTimer);"
        "if(frame!==null)cancelAnimationFrame(frame);probe.dispose();"
        "if(window.__xlqy_ground_click_probe===probe)"
        "delete window.__xlqy_ground_click_probe;};"
        "const finish=(reason,snapshot)=>{if(finished)return;finished=true;cleanup();"
        "resolve({...snapshot,click_witness:probe.down,click_events:probe.count,"
        "observation_reason:reason,observation_ms:Math.round(performance.now()-started)});};"
        "const schedule=()=>{frame=requestAnimationFrame(()=>{frame=null;"
        "if(pollTimer!==null){clearTimeout(pollTimer);pollTimer=null;}poll();});"
        "pollTimer=setTimeout(()=>{pollTimer=null;"
        "if(frame!==null){cancelAnimationFrame(frame);frame=null;}poll();},50);};"
        "const poll=()=>{if(finished)return;try{"
        "const r=JSON.parse(window.xlqy_render());"
        "const dialogue=r.ui_trace.nodes.filter(n=>"
        "n.visible&&n.id.startsWith('dialogue'));"
        "const navigation=r.player.last_navigation_request;"
        "const changed=probe.down!==null&&"
        "JSON.stringify(navigation)!==JSON.stringify(probe.down.navigation_before);"
        "const settled=performance.now()-started>=150;"
        "const interact=r.last_action_seq>"
        + str(before_action_seq)
        + "&&r.last_action?.kind==='interact';"
        "const snapshot={last_action_seq:r.last_action_seq,last_action:r.last_action,"
        "last_navigation_request:navigation,player_predicted:r.player.predicted,"
        "player_confirmed:r.player.confirmed,"
        "entities:r.entities.map(e=>({id:e.id,name:e.name,"
        "world_x:e.world_x,world_y:e.world_y})),dialogue_nodes:dialogue};"
        "if(dialogue.length||interact||(changed&&settled)||performance.now()>=deadline)"
        "return finish(dialogue.length?'dialogue':interact?'interact':"
        "changed?'fresh-navigation':'timeout',snapshot);schedule();"
        "}catch(error){if(!finished){finished=true;cleanup();reject(error);}}};"
        "deadlineTimer=setTimeout(poll,5000);poll();})"
    )


def click_clear_ground(
    browser: GameBrowser, preferred: tuple[int, int] = (120, 400)
) -> dict:
    """Send bounded real ground clicks until the server accepts clear ground."""
    excluded: set[tuple[int, int]] = set()
    attempts = []
    for _ in range(4):
        # Entity screen coordinates are relative to the moving player. A
        # pointer selected during a run can hit a different NPC by click time.
        wait_for_ground_origin(browser)
        click_token = uuid.uuid4().hex
        observation = browser.ev(arm_ground_click_js(click_token))
        assert not observation["dialogue_nodes"], {
            "reason": "dialogue visible before ground click",
            "preferred": preferred,
            "player_predicted": observation["player_predicted"],
            "dialogue_nodes": observation["dialogue_nodes"],
        }
        selected = select_clear_ground_logical(
            observation["entities"], preferred, excluded
        )
        logical_x, logical_y = selected["logical"]
        expected_navigation = expected_ground_navigation(
            observation["player_predicted"], selected["logical"]
        )
        canvas = observation["canvas"]
        scale = canvas["scale"]
        viewport_x = round(
            canvas["left"] + (canvas["width"] - 800 * scale) / 2 + logical_x * scale
        )
        viewport_y = round(
            canvas["top"] + (canvas["height"] - 600 * scale) / 2 + logical_y * scale
        )
        browser.pw("click-at", str(viewport_x), str(viewport_y))
        after = browser.ev(
            observe_ground_click_js(click_token, observation["last_action_seq"])
        )
        assert not after["dialogue_nodes"], {
            "reason": "ground click opened dialogue",
            "logical": selected["logical"],
            "viewport": [viewport_x, viewport_y],
            "preferred": preferred,
            "nearest_entity_before": selected["nearest_entity"],
            "player_predicted_before": observation["player_predicted"],
            "player_confirmed_before": observation["player_confirmed"],
            "last_action_seq_before": observation["last_action_seq"],
            "after": after,
        }
        actual_navigation = after["last_navigation_request"]
        assert actual_navigation is not None, after
        witness = after["click_witness"]
        witnessed_click = (
            after["click_events"] == 1
            and isinstance(witness, dict)
            and abs(witness["client_x"] - viewport_x) <= 1
            and abs(witness["client_y"] - viewport_y) <= 1
            and witness["navigation_before"] == observation["last_navigation_request"]
        )
        fresh_navigation = (
            witnessed_click and actual_navigation != witness["navigation_before"]
        )
        logical_offset = [logical_x - 400, logical_y - 300]
        inferred_click_origin = [
            actual_navigation[0] - logical_offset[0],
            actual_navigation[1] - logical_offset[1],
        ]
        navigation_error = navigation_origin_error(
            inferred_click_origin,
            observation["player_predicted"],
            after["player_predicted"],
            observation["player_confirmed"],
            after["player_confirmed"],
        )
        origin_tolerance = navigation_origin_tolerance(
            observation["player_predicted"], after["player_predicted"]
        )
        entity_clearance = navigation_entity_clearance(
            actual_navigation, [observation["entities"], after["entities"]]
        )
        assert not (
            after["last_action_seq"] > observation["last_action_seq"]
            and after["last_action"].get("kind") == "interact"
        ), after
        attempt = {
            **selected,
            "viewport": [viewport_x, viewport_y],
            "before_last_action_seq": observation["last_action_seq"],
            "actual_navigation": actual_navigation,
            "expected_navigation": expected_navigation,
            "inferred_click_origin": inferred_click_origin,
            "player_predicted_before": observation["player_predicted"],
            "player_predicted_after": after["player_predicted"],
            "player_confirmed_before": observation["player_confirmed"],
            "player_confirmed_after": after["player_confirmed"],
            "navigation_error": navigation_error,
            "origin_tolerance": origin_tolerance,
            "entity_clearance": entity_clearance,
            "witnessed_click": witnessed_click,
            "fresh_navigation": fresh_navigation,
            "after": after,
        }
        attempts.append(attempt)
        if (
            fresh_navigation
            and navigation_error <= origin_tolerance
            and entity_clearance > 36
        ):
            return {**attempt, "attempts": attempts}
        excluded.add((logical_x, logical_y))
    raise AssertionError(
        {"reason": "no accepted clear ground click", "attempts": attempts}
    )


def actor_sheet_url(requested_url: str) -> str:
    parts = urlsplit(requested_url)
    sprite_id = parts.path.rsplit("/", 1)[-1]
    assert parts.scheme in {"http", "https"} and parts.netloc and sprite_id
    revision = [
        (key, value) for key, value in parse_qsl(parts.query) if key == "asset-revision"
    ]
    return urlunsplit(
        (
            parts.scheme,
            parts.netloc,
            "/sheet/" + sprite_id,
            urlencode(revision),
            "",
        )
    )


def runtime_url(requested_url: str, asset_base: str) -> str:
    """Inject the authoritative asset origin into the page under test."""
    parts = urlsplit(requested_url)
    base_parts = urlsplit(asset_base)
    normalized_asset_base = asset_base.rstrip("/")
    if parts.scheme not in {"http", "https"} or not parts.netloc:
        raise ValueError("runtime URL must be an absolute HTTP(S) URL")
    if base_parts.scheme not in {"http", "https"} or not base_parts.netloc:
        raise ValueError("asset base must be an absolute HTTP(S) URL")

    query = parse_qsl(parts.query, keep_blank_values=True)
    configured = [value.rstrip("/") for key, value in query if key == "asset-base"]
    if configured and configured != [normalized_asset_base]:
        raise ValueError(
            "runtime URL asset-base conflicts with the explicit --asset-base"
        )
    query = [(key, value) for key, value in query if key != "asset-base"]
    query.append(("asset-base", normalized_asset_base))
    return urlunsplit(
        (parts.scheme, parts.netloc, parts.path, urlencode(query), parts.fragment)
    )


def expected_sheet_id(label: str) -> str:
    return Path(EXPECTED_ASSETS[label][0]).stem


def animal042_attack_condition() -> str:
    """Require the canonical living, sprite-backed source actor's real attack."""
    return (
        "t?.name==="
        + json.dumps(ANIMAL042_NAME)
        + "&&t.chr_file?.toLowerCase()==="
        + json.dumps(ANIMAL042_CHR.lower())
        + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite'"
        + "&&t.render_intent?.action==='攻击'"
        + "&&t.frame_url?.includes("
        + json.dumps("/sprite/" + expected_sheet_id("animal042-attack-v2") + "?")
        + ")"
        + "&&t.texture_url?.includes("
        + json.dumps("/sheet/" + expected_sheet_id("animal042-attack-v2") + "?")
        + ")"
        + "&&t.render_intent.requested_url.includes("
        + json.dumps("/sprite/" + expected_sheet_id("animal042-attack-v2") + "?")
        + ")"
    )


def animal042_visible_frame(consumer: dict) -> dict:
    """Map source-relative actor coordinates to the 800x600 game plane."""
    logical_center = [
        400 + float(consumer["screen_x"]),
        300 + float(consumer["screen_y"]),
    ]
    frame_bounds = [
        logical_center[0] - 157,
        logical_center[1] - 155,
        logical_center[0] - 157 + 320,
        logical_center[1] - 155 + 240,
    ]
    return {
        "logical_center": logical_center,
        "frame_bounds": frame_bounds,
        "center_in_viewport": (
            0 <= logical_center[0] < 800 and 0 <= logical_center[1] < 600
        ),
        "frame_intersects_viewport": (
            frame_bounds[0] < 800
            and frame_bounds[2] > 0
            and frame_bounds[1] < 600
            and frame_bounds[3] > 0
        ),
    }


WINDOW_FRAME_SETTLE_JS = (
    "new Promise(resolve=>{let done=false,frame=null;"
    "const settle=()=>{if(done)return;done=true;clearTimeout(timer);"
    "if(frame!==null)cancelAnimationFrame(frame);resolve(true);};"
    "const second=()=>{frame=null;settle();};"
    "const first=()=>{frame=null;if(!done)frame=requestAnimationFrame(second);};"
    "const timer=setTimeout(settle,150);frame=requestAnimationFrame(first);})"
)


def window(browser: GameBrowser, name: str, control: str, opened: bool = True) -> None:
    expression = "JSON.parse(window.xlqy_ui_state()).open"
    current = name in browser.ev(expression)
    attempts = 0
    while current != opened and attempts < 3:
        browser.click(control)
        attempts += 1
        # A long asset-selection run performs many real pointer interactions.
        # Chrome can occasionally deliver hover while one click is lost between
        # adjacent egui frames. Re-read authoritative UI state after two fresh
        # frames and retry the same real control; never mutate window state from
        # the test harness. A background tab may pause rAF indefinitely, so
        # settle after 150 ms at most and still re-read the authoritative state.
        browser.ev(WINDOW_FRAME_SETTLE_JS)
        current = name in browser.ev(expression)
    browser.wait(
        expression + ".includes(" + json.dumps(name) + ")===" + str(opened).lower()
    )


def starter_pet_transfer_plan(
    inventory: dict, bag_capacity: int = 1000
) -> tuple[dict, int]:
    """Return the equipped starter pet and a reversible empty bag slot."""
    equipped = [item for item in inventory["equip"] if item["index"] == 9]
    if len(equipped) != 1 or equipped[0]["name"] != "雪刃虎":
        raise ValueError("expected the equipped starter Snow Blade Tiger")
    if inventory.get("cursor"):
        raise ValueError("inventory cursor must be empty before pet transfer")
    occupied = {item["index"] for item in inventory["bag"]}
    bag_slot = next(
        (index for index in range(bag_capacity) if index not in occupied), None
    )
    if bag_slot is None:
        raise ValueError("starter inventory has no reversible empty bag slot")
    return equipped[0], bag_slot


def unequip_starter_pet(browser: GameBrowser, owner: str) -> dict:
    pet, bag_slot = starter_pet_transfer_plan(
        browser.ev(RENDER_STATE + ".inventory_state")
    )
    definition_id = pet["definition_id"]
    window(browser, "Inventory", "hud.action.inventory")
    browser.click("inventory.equip.9")
    browser.wait(CARRIED_ITEM)
    browser.click(f"inventory.bag.{bag_slot}")
    browser.wait(
        "!"
        + CARRIED_ITEM
        + "&&"
        + RENDER_STATE
        + ".inventory_state.bag.some(i=>i.index==="
        + str(bag_slot)
        + "&&i.definition_id==="
        + json.dumps(definition_id)
        + ")&&!"
        + RENDER_STATE
        + ".inventory_state.equip.some(i=>i.index===9)"
    )
    window(browser, "Inventory", "window.Inventory.close", False)
    browser.wait(
        "!"
        + RENDER_STATE
        + ".entities.some(e=>e.id==="
        + json.dumps("entity/pet/" + owner)
        + ")"
    )
    return {"item": pet, "bag_slot": bag_slot}


def restore_starter_pet(browser: GameBrowser, owner: str, transfer: dict) -> None:
    expected = transfer["item"]
    bag_slot = transfer["bag_slot"]
    state = browser.ev(RENDER_STATE + ".inventory_state")
    equipped = [item for item in state["equip"] if item["index"] == 9]
    if equipped:
        if (
            len(equipped) != 1
            or equipped[0]["definition_id"] != expected["definition_id"]
        ):
            raise ValueError("starter pet equipment slot changed before restore")
        return
    bag_items = [item for item in state["bag"] if item["index"] == bag_slot]
    if (
        len(bag_items) != 1
        or bag_items[0]["definition_id"] != expected["definition_id"]
        or state.get("cursor")
    ):
        raise ValueError("starter pet restore source changed")
    window(browser, "Inventory", "hud.action.inventory")
    browser.click(f"inventory.bag.{bag_slot}")
    browser.wait(CARRIED_ITEM)
    browser.click("inventory.equip.9")
    browser.wait(
        "!"
        + CARRIED_ITEM
        + "&&"
        + RENDER_STATE
        + ".inventory_state.equip.some(i=>i.index===9&&i.definition_id==="
        + json.dumps(expected["definition_id"])
        + ")"
    )
    window(browser, "Inventory", "window.Inventory.close", False)
    browser.wait(
        RENDER_STATE
        + ".entities.some(e=>e.id==="
        + json.dumps("entity/pet/" + owner)
        + "&&e.rendered_as==='sprite')"
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--cdp", default=DEFAULT_CDP_ENDPOINT)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--client-dist", type=Path)
    args = parser.parse_args()
    assert not args.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not args.out.exists(), "preserve previous evidence"
    configured_url = runtime_url(args.url, args.asset_base)
    if args.client_dist is not None:
        errors = audit_served_dist(args.client_dist, configured_url)
        if errors:
            raise RuntimeError("client-dist preflight failed: " + "; ".join(errors))
    args.work_dir.mkdir(parents=True)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    if args.cdp.rstrip("/") == DEFAULT_CDP_ENDPOINT:
        subprocess.run(
            [E2E_CHROME, "start"], check=True, capture_output=True, text=True
        )
        subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        )
    else:
        with urlopen(args.cdp.rstrip("/") + "/json/version", timeout=5) as response:
            if response.status != 200:
                raise RuntimeError(f"remote CDP health check failed: {response.status}")
    browser = GameBrowser(args.work_dir, args.cdp)
    report = {"status": "running", "assets": {}, "url": configured_url}
    owner = None
    pet_transfer = None
    pet_restored = False
    try:
        browser.pw("open", configured_url)
        browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
        report["websocket"] = browser.websocket_preflight()
        account = new_account_id()
        report["account"] = account
        register_warrior(browser, account)
        owner = browser.ev(RENDER_STATE + ".player.name")

        browser.ev("window.xlqy_debug?.(true);true")
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + NPC001_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==='焦二'&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc001-stand-v2") + "?")
            + ");})()"
        )
        report["npc001_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["npc001_consumer"]["render_intent"]["requested_url"]
        )
        npc001_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc001_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc001_sheet["status"] == 200, npc001_sheet
        assert npc001_sheet["content_type"] == "image/png", npc001_sheet
        assert npc001_sheet["cache_control"] == "no-cache", npc001_sheet
        assert npc001_sheet["sha256"] == EXPECTED_ASSETS["npc001-stand-v2"][1], (
            npc001_sheet
        )
        report["npc001_sheet"] = npc001_sheet

        # Arrange: replace the generic NPC001 actor with the canonical
        # /char/地图/华东/武夷山秘道/拾骨骷髅.chr source consumer. The fixture
        # selects a real server template; it does not force a client action or
        # sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + MONSTER001_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER001_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster001-stand-v2") + "?")
            + ");})()"
        )

        # Assert: the authoritative standing projection resolves the promoted
        # Monster001 atlas through the mutable no-cache endpoint.
        report["monster001_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["monster001_stand_consumer"]["render_intent"]["requested_url"]
        )
        monster001_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster001_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster001_stand_sheet["status"] == 200, monster001_stand_sheet
        assert monster001_stand_sheet["content_type"] == "image/png", (
            monster001_stand_sheet
        )
        assert monster001_stand_sheet["cache_control"] == "no-cache", (
            monster001_stand_sheet
        )
        assert (
            monster001_stand_sheet["sha256"]
            == EXPECTED_ASSETS["monster001-stand-v2"][1]
        ), monster001_stand_sheet
        report["monster001_stand_sheet"] = monster001_stand_sheet

        # The fresh account owns an aggressive starter pet. Detach it through
        # the ordinary inventory UI so it cannot race the two sequential
        # one-HP death fixtures that deliberately reuse one stable target ID.
        pet_transfer = unequip_starter_pet(browser, owner)
        report["pet_detached"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }

        # Arrange: use the same canonical Monster001 source template in the
        # one-HP fixture while the starter pet is detached. The client does not
        # force a death pose or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + MONSTER001_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER001_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster001-stand-v2") + "?")
            + ");})()"
        )
        arranged_monster001_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["monster001_death_arranged"] = arranged_monster001_death

        # Act: one ordinary FlatBuffers basic attack kills the source-backed
        # actor through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_monster001_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["monster001_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["monster001_death_action"]["result"] == "killed", report[
            "monster001_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER001_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("monster001-death-v2-with-original-direction")
                + "?"
            )
            + ");})()"
        )

        # Assert: the naturally dead actor resolves the exact audited 7+1
        # mixed atlas through the mutable no-cache endpoint.
        report["monster001_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["monster001_death_consumer"]["render_intent"]["requested_url"]
        )
        monster001_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster001_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster001_death_sheet["status"] == 200, monster001_death_sheet
        assert monster001_death_sheet["content_type"] == "image/png", (
            monster001_death_sheet
        )
        assert monster001_death_sheet["cache_control"] == "no-cache", (
            monster001_death_sheet
        )
        assert (
            monster001_death_sheet["sha256"]
            == EXPECTED_ASSETS["monster001-death-v2-with-original-direction"][1]
        ), monster001_death_sheet
        report["monster001_death_sheet"] = monster001_death_sheet

        # Keep the next sequential lethal fixture deterministic while the
        # player's authoritative attack clip completes.
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: while the starter pet remains detached, replace the corpse
        # with a one-HP canonical 流星骷髅. The fixture controls setup only; the
        # browser does not force its death action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + MONSTER002_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER002_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster002-stand-v2") + "?")
            + ");})()"
        )
        arranged_monster002_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["monster002_death_arranged"] = arranged_monster002_death

        # Assert: before the lethal action, the real one-HP actor resolves the
        # exact promoted standing atlas through the mutable no-cache endpoint.
        report["monster002_stand_consumer"] = arranged_monster002_death["target"]
        assert (
            "asset-revision=3"
            in report["monster002_stand_consumer"]["render_intent"]["requested_url"]
        )
        monster002_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster002_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster002_stand_sheet["status"] == 200, monster002_stand_sheet
        assert monster002_stand_sheet["content_type"] == "image/png", (
            monster002_stand_sheet
        )
        assert monster002_stand_sheet["cache_control"] == "no-cache", (
            monster002_stand_sheet
        )
        assert (
            monster002_stand_sheet["sha256"]
            == EXPECTED_ASSETS["monster002-stand-v2"][1]
        ), monster002_stand_sheet
        report["monster002_stand_sheet"] = monster002_stand_sheet

        # Act: kill that real one-HP source consumer through the ordinary
        # FlatBuffers player basic-attack path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_monster002_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["monster002_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["monster002_death_action"]["result"] == "killed", report[
            "monster002_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER002_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster002-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 80-frame Monster002 death atlas through the mutable no-cache endpoint.
        report["monster002_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["monster002_death_consumer"]["render_intent"]["requested_url"]
        )
        monster002_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster002_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster002_death_sheet["status"] == 200, monster002_death_sheet
        assert monster002_death_sheet["content_type"] == "image/png", (
            monster002_death_sheet
        )
        assert monster002_death_sheet["cache_control"] == "no-cache", (
            monster002_death_sheet
        )
        assert (
            monster002_death_sheet["sha256"]
            == EXPECTED_ASSETS["monster002-death-v2"][1]
        ), monster002_death_sheet
        report["monster002_death_sheet"] = monster002_death_sheet

        # Let the authoritative player clip settle before reusing the stable
        # preview target for the next independent lethal fixture.
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the same source template with the server-owned
        # one-HP fixture. The next action still travels through the normal
        # FlatBuffers basic-attack route and the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + NPC001_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==='焦二'&&t.source_hp===1"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc001-stand-v2") + "?")
            + ");})()"
        )
        arranged_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["npc001_death_arranged"] = arranged_death

        # Act: one normal authoritative attack kills the source actor.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["npc001_death_attempt"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["npc001_death_attempt"]["result"] == "killed", report[
            "npc001_death_attempt"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==='焦二'&&t.source_hp===0"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc001-death-v2") + "?")
            + ");})()"
        )

        # Assert: the real dead actor resolves the selected death atlas, not
        # merely a separately fetched file with the expected hash.
        death_state = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action:r.last_action,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["npc001_death_action"] = death_state["last_action"]
        report["npc001_death_consumer"] = death_state["target"]
        assert (
            "asset-revision=3"
            in report["npc001_death_consumer"]["render_intent"]["requested_url"]
        )
        npc001_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc001_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc001_death_sheet["status"] == 200, npc001_death_sheet
        assert npc001_death_sheet["content_type"] == "image/png", npc001_death_sheet
        assert npc001_death_sheet["cache_control"] == "no-cache", npc001_death_sheet
        assert npc001_death_sheet["sha256"] == EXPECTED_ASSETS["npc001-death-v2"][1], (
            npc001_death_sheet
        )
        report["npc001_death_sheet"] = npc001_death_sheet

        # Keep sequential lethal fixtures deterministic: the prior attack can
        # already be authoritative while the local player is still inside its
        # attack clip, where a second basic attack is correctly invalid-state.
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the dead NPC001 fixture with a one-HP real consumer
        # of /Char/人物/002.chr before any pet-combat queue is active.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + NPC002_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==='烟馆打手'&&t.source_hp===1"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc002-stand-v2") + "?")
            + ");})()"
        )
        arranged_npc002_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["npc002_death_arranged"] = arranged_npc002_death
        npc002_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_npc002_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert npc002_stand_sheet["status"] == 200, npc002_stand_sheet
        assert npc002_stand_sheet["content_type"] == "image/png", npc002_stand_sheet
        assert npc002_stand_sheet["cache_control"] == "no-cache", npc002_stand_sheet
        assert npc002_stand_sheet["sha256"] == EXPECTED_ASSETS["npc002-stand-v2"][1], (
            npc002_stand_sheet
        )
        report["npc002_stand_sheet"] = npc002_stand_sheet

        # Act: kill the source-backed fixture through the normal FlatBuffers
        # basic-attack command and authoritative server combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_npc002_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["npc002_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["npc002_death_action"]["result"] == "killed", report[
            "npc002_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==='烟馆打手'&&t.source_hp===0"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc002-death-v2") + "?")
            + ");})()"
        )

        # Assert: the dead NPC002 consumer resolves the exact newly approved
        # death atlas with the mutable-asset revision and revalidation policy.
        report["npc002_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["npc002_death_consumer"]["render_intent"]["requested_url"]
        )
        npc002_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc002_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc002_death_sheet["status"] == 200, npc002_death_sheet
        assert npc002_death_sheet["content_type"] == "image/png", npc002_death_sheet
        assert npc002_death_sheet["cache_control"] == "no-cache", npc002_death_sheet
        assert npc002_death_sheet["sha256"] == EXPECTED_ASSETS["npc002-death-v2"][1], (
            npc002_death_sheet
        )
        report["npc002_death_sheet"] = npc002_death_sheet

        # Keep the final lethal fixture deterministic while the starter pet is
        # still detached. Wait for the prior authoritative attack clip to end,
        # then replace NPC002 with the one-HP /Char/人物/003.chr consumer.
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + NPC003_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==='张大头'&&t.source_hp===1"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc003-stand-v2") + "?")
            + ");})()"
        )
        report["npc003_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["npc003_stand_consumer"]["render_intent"]["requested_url"]
        )
        npc003_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc003_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc003_stand_sheet["status"] == 200, npc003_stand_sheet
        assert npc003_stand_sheet["content_type"] == "image/png", npc003_stand_sheet
        assert npc003_stand_sheet["cache_control"] == "no-cache", npc003_stand_sheet
        assert npc003_stand_sheet["sha256"] == EXPECTED_ASSETS["npc003-stand-v2"][1], (
            npc003_stand_sheet
        )
        report["npc003_stand_sheet"] = npc003_stand_sheet
        arranged_npc003_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["npc003_death_arranged"] = arranged_npc003_death

        # Act: kill the ordinary source-backed fixture through the normal
        # authoritative basic-attack route.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_npc003_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["npc003_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["npc003_death_action"]["result"] == "killed", report[
            "npc003_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==='张大头'&&t.source_hp===0"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc003-death-v2") + "?")
            + ");})()"
        )

        # Assert: the dead NPC003 consumer resolves the exact promoted atlas,
        # including the mutable-asset revision and no-cache policy.
        report["npc003_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["npc003_death_consumer"]["render_intent"]["requested_url"]
        )
        npc003_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc003_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc003_death_sheet["status"] == 200, npc003_death_sheet
        assert npc003_death_sheet["content_type"] == "image/png", npc003_death_sheet
        assert npc003_death_sheet["cache_control"] == "no-cache", npc003_death_sheet
        assert npc003_death_sheet["sha256"] == EXPECTED_ASSETS["npc003-death-v2"][1], (
            npc003_death_sheet
        )
        report["npc003_death_sheet"] = npc003_death_sheet

        # Restore the exact starter pet before the two ordinary pet-combat
        # projections below. This also proves the test-only isolation step is
        # fully reversible through player-visible inventory operations.
        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored"] = True

        # Arrange: engage the same canonical Monster001 consumer with the
        # restored starter pet beyond attack range. The server owns the chase;
        # the browser does not force an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + MONSTER001_TEMPLATE)
            + ");true"
        )

        # Act: observe the authoritative running projection before combat
        # closes the distance.
        report["monster001_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(MONSTER001_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster001-run-v2") + "?")
            + ")",
        )

        # Assert: the live consumer resolves the exact newly promoted running
        # atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["monster001_run_consumer"]["render_intent"]["requested_url"]
        )
        monster001_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster001_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster001_run_sheet["status"] == 200, monster001_run_sheet
        assert monster001_run_sheet["content_type"] == "image/png", monster001_run_sheet
        assert monster001_run_sheet["cache_control"] == "no-cache", monster001_run_sheet
        assert (
            monster001_run_sheet["sha256"] == EXPECTED_ASSETS["monster001-run-v2"][1]
        ), monster001_run_sheet
        report["monster001_run_sheet"] = monster001_run_sheet

        # Act: let the same authoritative actor close range and naturally
        # enter its source-defined attack projection.
        report["monster001_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(MONSTER001_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster001-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural combat projection resolves the exact promoted
        # Monster001 attack atlas and mutable no-cache endpoint.
        assert (
            "asset-revision=3"
            in report["monster001_attack_consumer"]["render_intent"]["requested_url"]
        )
        monster001_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster001_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster001_attack_sheet["status"] == 200, monster001_attack_sheet
        assert monster001_attack_sheet["content_type"] == "image/png", (
            monster001_attack_sheet
        )
        assert monster001_attack_sheet["cache_control"] == "no-cache", (
            monster001_attack_sheet
        )
        assert (
            monster001_attack_sheet["sha256"]
            == EXPECTED_ASSETS["monster001-attack-v2"][1]
        ), monster001_attack_sheet
        report["monster001_attack_sheet"] = monster001_attack_sheet

        # Arrange: replace Monster001 with the canonical 武夷山秘道
        # 流星骷髅 template and engage it through the same server-owned pet
        # combat route. The browser never assigns an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + MONSTER002_TEMPLATE)
            + ");true"
        )

        # Act: first observe the authoritative chase while the actor closes
        # range. The browser never assigns the action or sprite URL.
        report["monster002_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(MONSTER002_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster002-run-v2") + "?")
            + ")",
        )

        # Assert: that natural chase resolves the exact promoted Monster002
        # running atlas through the mutable no-cache endpoint.
        assert (
            "asset-revision=3"
            in report["monster002_run_consumer"]["render_intent"]["requested_url"]
        )
        monster002_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster002_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster002_run_sheet["status"] == 200, monster002_run_sheet
        assert monster002_run_sheet["content_type"] == "image/png", monster002_run_sheet
        assert monster002_run_sheet["cache_control"] == "no-cache", monster002_run_sheet
        assert (
            monster002_run_sheet["sha256"] == EXPECTED_ASSETS["monster002-run-v2"][1]
        ), monster002_run_sheet
        report["monster002_run_sheet"] = monster002_run_sheet

        # Act: allow the authoritative actor AI to finish closing range and
        # naturally project its source-defined attack action.
        report["monster002_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(MONSTER002_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster002-attack-v2") + "?")
            + ")",
        )

        # Assert: that natural combat projection resolves the exact promoted
        # Monster002 attack atlas through the mutable no-cache endpoint.
        assert (
            "asset-revision=3"
            in report["monster002_attack_consumer"]["render_intent"]["requested_url"]
        )
        monster002_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster002_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster002_attack_sheet["status"] == 200, monster002_attack_sheet
        assert monster002_attack_sheet["content_type"] == "image/png", (
            monster002_attack_sheet
        )
        assert monster002_attack_sheet["cache_control"] == "no-cache", (
            monster002_attack_sheet
        )
        assert (
            monster002_attack_sheet["sha256"]
            == EXPECTED_ASSETS["monster002-attack-v2"][1]
        ), monster002_attack_sheet
        report["monster002_attack_sheet"] = monster002_attack_sheet

        # Arrange: replace Monster002 with the canonical 鬼火骷髅 consumer in
        # the non-combat preview fixture. The server chooses its source-defined
        # standing action; the browser does not assign an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + MONSTER003_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER003_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster003-stand-v2") + "?")
            + ");})()"
        )
        report["monster003_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["monster003_stand_consumer"]["render_intent"]["requested_url"]
        )
        monster003_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster003_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster003_stand_sheet["status"] == 200, monster003_stand_sheet
        assert monster003_stand_sheet["content_type"] == "image/png", (
            monster003_stand_sheet
        )
        assert monster003_stand_sheet["cache_control"] == "no-cache", (
            monster003_stand_sheet
        )
        assert (
            monster003_stand_sheet["sha256"]
            == EXPECTED_ASSETS["monster003-stand-v2"][1]
        ), monster003_stand_sheet
        report["monster003_stand_sheet"] = monster003_stand_sheet

        # Act: replace the standing fixture with the source-identical combat
        # fixture and atomically observe its short-lived authoritative chase.
        # The browser does not assign an action, direction, frame or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + MONSTER003_TEMPLATE)
            + ");true"
        )
        report["monster003_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(MONSTER003_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster003-run-v2") + "?")
            + ")",
        )

        # Assert: the natural chase resolves the exact promoted running atlas
        # through the mutable no-cache endpoint.
        assert (
            "asset-revision=3"
            in report["monster003_run_consumer"]["render_intent"]["requested_url"]
        )
        monster003_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster003_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster003_run_sheet["status"] == 200, monster003_run_sheet
        assert monster003_run_sheet["content_type"] == "image/png", monster003_run_sheet
        assert monster003_run_sheet["cache_control"] == "no-cache", monster003_run_sheet
        assert (
            monster003_run_sheet["sha256"] == EXPECTED_ASSETS["monster003-run-v2"][1]
        ), monster003_run_sheet
        report["monster003_run_sheet"] = monster003_run_sheet

        # Act: allow the authoritative actor AI to enter its source-defined
        # attack action naturally; the browser does not assign an action or
        # construct a sprite URL.
        report["monster003_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(MONSTER003_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster003-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural combat projection resolves the exact promoted
        # Monster003 atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["monster003_attack_consumer"]["render_intent"]["requested_url"]
        )
        monster003_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster003_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster003_attack_sheet["status"] == 200, monster003_attack_sheet
        assert monster003_attack_sheet["content_type"] == "image/png", (
            monster003_attack_sheet
        )
        assert monster003_attack_sheet["cache_control"] == "no-cache", (
            monster003_attack_sheet
        )
        assert (
            monster003_attack_sheet["sha256"]
            == EXPECTED_ASSETS["monster003-attack-v2"][1]
        ), monster003_attack_sheet
        report["monster003_attack_sheet"] = monster003_attack_sheet

        # Arrange: replace the combat fixture with the same canonical
        # 鬼火骷髅 at one HP after detaching the starter pet. Detaching first
        # prevents an already queued pet strike from killing the new fixture
        # before the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_monster003_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + MONSTER003_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER003_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite';})()"
        )
        arranged_monster003_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["monster003_death_arranged"] = arranged_monster003_death

        # Act: kill the real one-HP source consumer through the ordinary
        # FlatBuffers player basic-attack path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_monster003_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["monster003_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["monster003_death_action"]["result"] == "killed", report[
            "monster003_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(MONSTER003_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("monster003-death-v2-with-original-direction")
                + "?"
            )
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact mixed V2
        # atlas, including its explicitly retained canonical direction-one
        # fallback, through the mutable no-cache sheet endpoint.
        report["monster003_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["monster003_death_consumer"]["render_intent"]["requested_url"]
        )
        monster003_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["monster003_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert monster003_death_sheet["status"] == 200, monster003_death_sheet
        assert monster003_death_sheet["content_type"] == "image/png", (
            monster003_death_sheet
        )
        assert monster003_death_sheet["cache_control"] == "no-cache", (
            monster003_death_sheet
        )
        assert (
            monster003_death_sheet["sha256"]
            == EXPECTED_ASSETS["monster003-death-v2-with-original-direction"][1]
        ), monster003_death_sheet
        report["monster003_death_sheet"] = monster003_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_monster003_death"] = True

        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: install the ordinary canonical 红蚂蚁 preview actor. The
        # server selects its source-defined standing action; the browser does
        # not force an action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + ANIMAL027_TEMPLATE)
            + ");true"
        )

        # Act: observe the server-owned standing projection for the real
        # source consumer.
        report["animal027_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL027_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal027-stand-v2") + "?")
            + ")",
        )

        # Assert: the natural standing request resolves the exact installed
        # V2 atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["animal027_stand_consumer"]["render_intent"]["requested_url"]
        )
        animal027_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal027_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal027_stand_sheet["status"] == 200, animal027_stand_sheet
        assert animal027_stand_sheet["content_type"] == "image/png", (
            animal027_stand_sheet
        )
        assert animal027_stand_sheet["cache_control"] == "no-cache", (
            animal027_stand_sheet
        )
        assert (
            animal027_stand_sheet["sha256"] == EXPECTED_ASSETS["animal027-stand-v2"][1]
        ), animal027_stand_sheet
        report["animal027_stand_sheet"] = animal027_stand_sheet

        # Arrange: use the real 红蚂蚁 source consumer and let server-owned
        # combat AI engage the equipped starter pet. The client does not force
        # an action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL027_TEMPLATE)
            + ");true"
        )

        # Act: observe its naturally selected source attack projection.
        report["animal027_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL027_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal027-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural combat request resolves the exact installed V2
        # atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["animal027_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal027_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal027_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal027_attack_sheet["status"] == 200, animal027_attack_sheet
        assert animal027_attack_sheet["content_type"] == "image/png", (
            animal027_attack_sheet
        )
        assert animal027_attack_sheet["cache_control"] == "no-cache", (
            animal027_attack_sheet
        )
        assert (
            animal027_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal027-attack-v2"][1]
        ), animal027_attack_sheet
        report["animal027_attack_sheet"] = animal027_attack_sheet

        # Arrange: detach the starter pet before replacing the combat actor
        # with the same canonical 红蚂蚁 at one HP. This prevents a queued pet
        # strike from racing the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal027_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL027_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL027_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite';})()"
        )
        arranged_animal027_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal027_death_arranged"] = arranged_animal027_death

        # Act: kill the one-HP source consumer through the ordinary
        # FlatBuffers player basic-attack path. The browser does not set the
        # death action, direction, frame or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal027_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal027_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal027_death_action"]["result"] == "killed", report[
            "animal027_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL027_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal027-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact installed
        # V2 death atlas through the mutable no-cache sheet endpoint.
        report["animal027_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal027_death_consumer"]["render_intent"]["requested_url"]
        )
        animal027_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal027_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal027_death_sheet["status"] == 200, animal027_death_sheet
        assert animal027_death_sheet["content_type"] == "image/png", (
            animal027_death_sheet
        )
        assert animal027_death_sheet["cache_control"] == "no-cache", (
            animal027_death_sheet
        )
        assert (
            animal027_death_sheet["sha256"] == EXPECTED_ASSETS["animal027-death-v2"][1]
        ), animal027_death_sheet
        report["animal027_death_sheet"] = animal027_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal027_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: spawn the canonical 大马蜂 in the ordinary non-combat
        # preview fixture.  The browser does not set its render action,
        # direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL028_TEMPLATE)
            + ");true"
        )

        # Act: observe the real consumer naturally projecting the source
        # standing action before any combat command is issued.
        report["animal028_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL028_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal028-stand-v2") + "?")
            + ")",
        )

        # Assert: the runtime-selected mutable sheet is the exact promoted V2
        # atlas and remains non-cacheable while local assets are replaceable.
        assert (
            "asset-revision=3"
            in report["animal028_stand_consumer"]["render_intent"]["requested_url"]
        )
        animal028_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal028_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal028_stand_sheet["status"] == 200, animal028_stand_sheet
        assert animal028_stand_sheet["content_type"] == "image/png", (
            animal028_stand_sheet
        )
        assert animal028_stand_sheet["cache_control"] == "no-cache", (
            animal028_stand_sheet
        )
        assert (
            animal028_stand_sheet["sha256"] == EXPECTED_ASSETS["animal028-stand-v2"][1]
        ), animal028_stand_sheet
        report["animal028_stand_sheet"] = animal028_stand_sheet

        # Arrange: replace the red-ant corpse with the canonical 大马蜂 and
        # let ordinary server-owned combat AI engage the restored starter pet.
        # The client does not force an action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL028_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase before the actor
        # reaches attack range. This binds the newly selected Animal028 running
        # atlas to a real canonical consumer rather than a bare file fetch.
        report["animal028_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL028_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal028-run-v2") + "?")
            + ")",
        )

        # Assert: the natural running request resolves the exact installed V2
        # atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["animal028_run_consumer"]["render_intent"]["requested_url"]
        )
        animal028_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal028_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal028_run_sheet["status"] == 200, animal028_run_sheet
        assert animal028_run_sheet["content_type"] == "image/png", animal028_run_sheet
        assert animal028_run_sheet["cache_control"] == "no-cache", animal028_run_sheet
        assert (
            animal028_run_sheet["sha256"] == EXPECTED_ASSETS["animal028-run-v2"][1]
        ), animal028_run_sheet
        report["animal028_run_sheet"] = animal028_run_sheet

        # Act: observe the real consumer naturally entering its source attack
        # after the independently proven chase phase.
        report["animal028_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL028_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal028-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural attack request resolves the exact installed V2
        # atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["animal028_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal028_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal028_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal028_attack_sheet["status"] == 200, animal028_attack_sheet
        assert animal028_attack_sheet["content_type"] == "image/png", (
            animal028_attack_sheet
        )
        assert animal028_attack_sheet["cache_control"] == "no-cache", (
            animal028_attack_sheet
        )
        assert (
            animal028_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal028-attack-v2"][1]
        ), animal028_attack_sheet
        report["animal028_attack_sheet"] = animal028_attack_sheet

        # Arrange: detach the starter pet before replacing the combat actor
        # with the same canonical 大马蜂 at one HP. This prevents a queued pet
        # strike from racing the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal028_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL028_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL028_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite';})()"
        )
        arranged_animal028_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal028_death_arranged"] = arranged_animal028_death

        # Act: kill the one-HP source consumer through the ordinary
        # FlatBuffers player basic-attack path. The browser does not set the
        # death action, direction, frame or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal028_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal028_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal028_death_action"]["result"] == "killed", report[
            "animal028_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL028_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal028-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact installed
        # V2 death atlas through the mutable no-cache sheet endpoint.
        report["animal028_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal028_death_consumer"]["render_intent"]["requested_url"]
        )
        animal028_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal028_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal028_death_sheet["status"] == 200, animal028_death_sheet
        assert animal028_death_sheet["content_type"] == "image/png", (
            animal028_death_sheet
        )
        assert animal028_death_sheet["cache_control"] == "no-cache", (
            animal028_death_sheet
        )
        assert (
            animal028_death_sheet["sha256"] == EXPECTED_ASSETS["animal028-death-v2"][1]
        ), animal028_death_sheet
        report["animal028_death_sheet"] = animal028_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal028_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the Animal028 corpse with the canonical Animal029
        # bat and let ordinary server-owned combat AI engage the restored
        # starter pet. The client does not set the action, direction, frame,
        # or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL029_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase before the bat
        # reaches attack range. This binds the newly selected running atlas to
        # the canonical consumer rather than merely proving a reachable file.
        report["animal029_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL029_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal029-run-v2") + "?")
            + ")",
        )

        # Assert: the naturally projected request addresses a valid source
        # direction and one of the six frames, then resolves the exact V2 atlas
        # through the mutable no-cache sheet endpoint.
        animal029_run_url = report["animal029_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal029_run_url
        animal029_run_query = dict(parse_qsl(urlsplit(animal029_run_url).query))
        assert 0 <= int(animal029_run_query["d"]) < 8
        assert 0 <= int(animal029_run_query["f"]) < 6
        animal029_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal029_run_url),
        )
        assert animal029_run_sheet["status"] == 200, animal029_run_sheet
        assert animal029_run_sheet["content_type"] == "image/png", animal029_run_sheet
        assert animal029_run_sheet["cache_control"] == "no-cache", animal029_run_sheet
        assert (
            animal029_run_sheet["sha256"] == EXPECTED_ASSETS["animal029-run-v2"][1]
        ), animal029_run_sheet
        report["animal029_run_sheet"] = animal029_run_sheet

        # Act: observe the source consumer naturally entering its attack
        # action after the independently proven chase. This proves the 19-frame
        # long-action atlas is selected by a real canonical actor rather than
        # only being reachable as a file.
        report["animal029_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL029_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal029-attack-v2") + "?")
            + ")",
        )

        # Assert: the naturally projected request addresses a valid source
        # direction and one of the 19 frames, then resolves the exact promoted
        # V2 atlas through the mutable no-cache sheet endpoint.
        animal029_attack_url = report["animal029_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal029_attack_url
        animal029_attack_query = dict(parse_qsl(urlsplit(animal029_attack_url).query))
        assert 0 <= int(animal029_attack_query["d"]) < 8
        assert 0 <= int(animal029_attack_query["f"]) < 19
        animal029_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal029_attack_url),
        )
        assert animal029_attack_sheet["status"] == 200, animal029_attack_sheet
        assert animal029_attack_sheet["content_type"] == "image/png", (
            animal029_attack_sheet
        )
        assert animal029_attack_sheet["cache_control"] == "no-cache", (
            animal029_attack_sheet
        )
        assert (
            animal029_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal029-attack-v2"][1]
        ), animal029_attack_sheet
        report["animal029_attack_sheet"] = animal029_attack_sheet

        # Arrange: detach the starter pet before replacing the combat actor
        # with the same canonical bat at one HP. This prevents a queued pet
        # strike from racing the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal029_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL029_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL029_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal029-stand-v2") + "?")
            + ");})()"
        )

        # Act: observe the ordinary one-HP preview fixture in its server-owned
        # standing state. The browser does not set its action, direction,
        # frame, or sprite URL.
        report["animal029_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )

        # Assert: the naturally projected stand request addresses a valid
        # source direction and one of the twelve frames, then resolves the
        # exact installed V2 atlas through the mutable no-cache endpoint.
        animal029_stand_url = report["animal029_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal029_stand_url
        animal029_stand_query = dict(parse_qsl(urlsplit(animal029_stand_url).query))
        assert 0 <= int(animal029_stand_query["d"]) < 8
        assert 0 <= int(animal029_stand_query["f"]) < 12
        animal029_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal029_stand_url),
        )
        assert animal029_stand_sheet["status"] == 200, animal029_stand_sheet
        assert animal029_stand_sheet["content_type"] == "image/png", (
            animal029_stand_sheet
        )
        assert animal029_stand_sheet["cache_control"] == "no-cache", (
            animal029_stand_sheet
        )
        assert (
            animal029_stand_sheet["sha256"] == EXPECTED_ASSETS["animal029-stand-v2"][1]
        ), animal029_stand_sheet
        report["animal029_stand_sheet"] = animal029_stand_sheet

        arranged_animal029_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal029_death_arranged"] = arranged_animal029_death

        # Act: kill the one-HP canonical consumer through the ordinary
        # FlatBuffers player basic-attack path. The browser does not set the
        # death action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal029_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal029_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal029_death_action"]["result"] == "killed", report[
            "animal029_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL029_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal029-death-v2") + "?")
            + ");})()"
        )

        # Assert: the natural death request addresses one of the fourteen
        # source frames and resolves the exact promoted V2 atlas.
        report["animal029_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal029_death_url = report["animal029_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal029_death_url
        animal029_death_query = dict(parse_qsl(urlsplit(animal029_death_url).query))
        assert 0 <= int(animal029_death_query["d"]) < 8
        assert 0 <= int(animal029_death_query["f"]) < 14
        animal029_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal029_death_url),
        )
        assert animal029_death_sheet["status"] == 200, animal029_death_sheet
        assert animal029_death_sheet["content_type"] == "image/png", (
            animal029_death_sheet
        )
        assert animal029_death_sheet["cache_control"] == "no-cache", (
            animal029_death_sheet
        )
        assert (
            animal029_death_sheet["sha256"] == EXPECTED_ASSETS["animal029-death-v2"][1]
        ), animal029_death_sheet
        report["animal029_death_sheet"] = animal029_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal029_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the dead bat with the canonical Wuyi Mountain
        # Animal030 consumer through the ordinary server-owned pet-combat
        # fixture. The browser does not set action, direction, frame, or URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL030_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase before the cobra
        # reaches attack range. The browser does not set action, direction,
        # frame, or URL.
        report["animal030_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL030_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/眼镜蛇.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal030-run-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the ten canonical
        # source frames and resolves the exact complete V2 atlas.
        animal030_run_url = report["animal030_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal030_run_url
        animal030_run_query = dict(parse_qsl(urlsplit(animal030_run_url).query))
        assert 0 <= int(animal030_run_query["d"]) < 8
        assert 0 <= int(animal030_run_query["f"]) < 10
        animal030_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal030_run_url),
        )
        assert animal030_run_sheet["status"] == 200, animal030_run_sheet
        assert animal030_run_sheet["content_type"] == "image/png", animal030_run_sheet
        assert animal030_run_sheet["cache_control"] == "no-cache", animal030_run_sheet
        assert (
            animal030_run_sheet["sha256"] == EXPECTED_ASSETS["animal030-run-v2"][1]
        ), animal030_run_sheet
        report["animal030_run_sheet"] = animal030_run_sheet

        # Act: after the independently proven chase, let normal combat AI move
        # into range and naturally project the cobra's attack action.
        report["animal030_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL030_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/眼镜蛇.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal030-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the ten source frames
        # and resolves the exact newly installed V2 atlas through the mutable
        # no-cache actor endpoint.
        animal030_attack_url = report["animal030_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal030_attack_url
        animal030_attack_query = dict(parse_qsl(urlsplit(animal030_attack_url).query))
        assert 0 <= int(animal030_attack_query["d"]) < 8
        assert 0 <= int(animal030_attack_query["f"]) < 10
        animal030_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal030_attack_url),
        )
        assert animal030_attack_sheet["status"] == 200, animal030_attack_sheet
        assert animal030_attack_sheet["content_type"] == "image/png", (
            animal030_attack_sheet
        )
        assert animal030_attack_sheet["cache_control"] == "no-cache", (
            animal030_attack_sheet
        )
        assert (
            animal030_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal030-attack-v2"][1]
        ), animal030_attack_sheet
        report["animal030_attack_sheet"] = animal030_attack_sheet

        # Arrange: detach the starter pet before replacing the combat actor
        # with a one-HP canonical cobra. This prevents a queued pet strike from
        # racing the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal030_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL030_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL030_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/眼镜蛇.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal030_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal030_death_arranged"] = arranged_animal030_death

        # Assert: before the lethal action, the ordinary living Wuyi Mountain
        # consumer naturally projects the mixed V2/original standing atlas.
        # The browser does not set action, direction, frame, or sprite URL.
        animal030_stand_url = arranged_animal030_death["target"]["render_intent"][
            "requested_url"
        ]
        assert (
            "/sprite/"
            + expected_sheet_id("animal030-stand-v2-with-original-direction")
            + "?"
            in animal030_stand_url
        ), arranged_animal030_death
        assert "asset-revision=3" in animal030_stand_url
        animal030_stand_query = dict(parse_qsl(urlsplit(animal030_stand_url).query))
        assert 0 <= int(animal030_stand_query["d"]) < 8
        assert 0 <= int(animal030_stand_query["f"]) < 10
        animal030_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal030_stand_url),
        )
        assert animal030_stand_sheet["status"] == 200, animal030_stand_sheet
        assert animal030_stand_sheet["content_type"] == "image/png", (
            animal030_stand_sheet
        )
        assert animal030_stand_sheet["cache_control"] == "no-cache", (
            animal030_stand_sheet
        )
        assert (
            animal030_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal030-stand-v2-with-original-direction"][1]
        ), animal030_stand_sheet
        report["animal030_stand_sheet"] = animal030_stand_sheet

        # Act: kill the ordinary one-HP source consumer through the real
        # FlatBuffers basic-attack path. The browser does not set the death
        # action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal030_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal030_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal030_death_action"]["result"] == "killed", report[
            "animal030_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL030_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/眼镜蛇.chr'"
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal030-death-v2") + "?")
            + ");})()"
        )

        # Assert: the server-projected request addresses one of the ten source
        # frames and resolves the exact promoted V2 atlas through the mutable
        # no-cache actor endpoint.
        report["animal030_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal030_death_url = report["animal030_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal030_death_url
        animal030_death_query = dict(parse_qsl(urlsplit(animal030_death_url).query))
        assert 0 <= int(animal030_death_query["d"]) < 8
        assert 0 <= int(animal030_death_query["f"]) < 10
        animal030_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal030_death_url),
        )
        assert animal030_death_sheet["status"] == 200, animal030_death_sheet
        assert animal030_death_sheet["content_type"] == "image/png", (
            animal030_death_sheet
        )
        assert animal030_death_sheet["cache_control"] == "no-cache", (
            animal030_death_sheet
        )
        assert (
            animal030_death_sheet["sha256"] == EXPECTED_ASSETS["animal030-death-v2"][1]
        ), animal030_death_sheet
        report["animal030_death_sheet"] = animal030_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal030_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: the preceding cumulative matrix can leave the player beside
        # source terrain where two independently replanning melee actors stall
        # on opposite sides of a corner. Move through one ordinary, verified
        # clear-ground click before creating the next fixture; the server still
        # chooses the route and the combat actors still choose their actions.
        animal031_fixture_ground = click_clear_ground(browser)
        report["animal031_fixture_click"] = animal031_fixture_ground["viewport"]
        report["animal031_fixture_ground"] = animal031_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the dead cobra with the canonical Wuyi Mountain
        # Animal031 consumer through the ordinary server-owned pet-combat
        # fixture. The browser does not set action, direction, frame, or URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL031_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase. This binds the
        # complete running atlas to a real Wuyi Mountain viper consumer before
        # it reaches attack range; the browser does not set motion or a URL.
        report["animal031_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL031_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/蝮蛇.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal031-run-v2") + "?")
            + ")",
        )
        animal031_run_url = report["animal031_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal031_run_url
        animal031_run_query = dict(parse_qsl(urlsplit(animal031_run_url).query))
        assert 0 <= int(animal031_run_query["d"]) < 8
        assert 0 <= int(animal031_run_query["f"]) < 10
        animal031_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal031_run_url),
        )
        assert animal031_run_sheet["status"] == 200, animal031_run_sheet
        assert animal031_run_sheet["content_type"] == "image/png", animal031_run_sheet
        assert animal031_run_sheet["cache_control"] == "no-cache", animal031_run_sheet
        assert (
            animal031_run_sheet["sha256"] == EXPECTED_ASSETS["animal031-run-v2"][1]
        ), animal031_run_sheet
        report["animal031_run_sheet"] = animal031_run_sheet

        # Act: let the ordinary combat AI close range and naturally project
        # the viper's attack action against the restored starter pet.
        report["animal031_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL031_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/蝮蛇.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal031-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the ten canonical
        # frames and resolves the exact installed V2 atlas through the
        # mutable no-cache actor endpoint.
        animal031_attack_url = report["animal031_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal031_attack_url
        animal031_attack_query = dict(parse_qsl(urlsplit(animal031_attack_url).query))
        assert 0 <= int(animal031_attack_query["d"]) < 8
        assert 0 <= int(animal031_attack_query["f"]) < 10
        animal031_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal031_attack_url),
        )
        assert animal031_attack_sheet["status"] == 200, animal031_attack_sheet
        assert animal031_attack_sheet["content_type"] == "image/png", (
            animal031_attack_sheet
        )
        assert animal031_attack_sheet["cache_control"] == "no-cache", (
            animal031_attack_sheet
        )
        assert (
            animal031_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal031-attack-v2"][1]
        ), animal031_attack_sheet
        report["animal031_attack_sheet"] = animal031_attack_sheet

        # Arrange: detach the starter pet before replacing the combat viper
        # with the ordinary one-HP reward fixture. This prevents pet combat
        # from racing the player's authoritative lethal action; the browser
        # does not set an action, direction, frame, position, or sprite URL.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal031_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL031_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL031_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/蝮蛇.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal031_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal031_death_arranged"] = arranged_animal031_death

        # Assert: before the lethal action, the ordinary living Wuyi Mountain
        # consumer naturally projects the complete V2 standing atlas. The
        # browser does not set action, direction, frame, or sprite URL.
        animal031_stand_url = arranged_animal031_death["target"]["render_intent"][
            "requested_url"
        ]
        assert (
            "/sprite/" + expected_sheet_id("animal031-stand-v2") + "?"
            in animal031_stand_url
        ), arranged_animal031_death
        assert "asset-revision=3" in animal031_stand_url
        animal031_stand_query = dict(parse_qsl(urlsplit(animal031_stand_url).query))
        assert 0 <= int(animal031_stand_query["d"]) < 8
        assert 0 <= int(animal031_stand_query["f"]) < 10
        animal031_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal031_stand_url),
        )
        assert animal031_stand_sheet["status"] == 200, animal031_stand_sheet
        assert animal031_stand_sheet["content_type"] == "image/png", (
            animal031_stand_sheet
        )
        assert animal031_stand_sheet["cache_control"] == "no-cache", (
            animal031_stand_sheet
        )
        assert (
            animal031_stand_sheet["sha256"] == EXPECTED_ASSETS["animal031-stand-v2"][1]
        ), animal031_stand_sheet
        report["animal031_stand_sheet"] = animal031_stand_sheet

        # Act: kill the real source-backed viper through the ordinary
        # FlatBuffers player basic-attack path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal031_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal031_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal031_death_action"]["result"] == "killed", report[
            "animal031_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL031_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/蝮蛇.chr'"
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal031-death-v2") + "?")
            + ");})()"
        )

        # Assert: the natural death request addresses one of the six source
        # frames and resolves the exact installed V2 atlas through the mutable
        # no-cache actor endpoint.
        report["animal031_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal031_death_url = report["animal031_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal031_death_url
        animal031_death_query = dict(parse_qsl(urlsplit(animal031_death_url).query))
        assert 0 <= int(animal031_death_query["d"]) < 8
        assert 0 <= int(animal031_death_query["f"]) < 6
        animal031_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal031_death_url),
        )
        assert animal031_death_sheet["status"] == 200, animal031_death_sheet
        assert animal031_death_sheet["content_type"] == "image/png", (
            animal031_death_sheet
        )
        assert animal031_death_sheet["cache_control"] == "no-cache", (
            animal031_death_sheet
        )
        assert (
            animal031_death_sheet["sha256"] == EXPECTED_ASSETS["animal031-death-v2"][1]
        ), animal031_death_sheet
        report["animal031_death_sheet"] = animal031_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal031_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: move through an ordinary collision-checked ground click so
        # the next melee fixture has a verified clear route to the restored
        # pet. Then install the canonical Wuyi Mountain bamboo viper consumer;
        # the browser does not assign its action, direction, frame, or URL.
        animal032_fixture_ground = click_clear_ground(browser)
        report["animal032_fixture_click"] = animal032_fixture_ground["viewport"]
        report["animal032_fixture_ground"] = animal032_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL032_TEMPLATE)
            + ");true"
        )

        # Act: wait for server-owned combat AI to close range and naturally
        # project the bamboo viper attack through its source-backed CHR.
        report["animal032_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL032_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/竹叶青.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal032-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the ten canonical
        # frames and resolves the exact installed V2 atlas through the mutable
        # no-cache actor endpoint.
        animal032_attack_url = report["animal032_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal032_attack_url
        animal032_attack_query = dict(parse_qsl(urlsplit(animal032_attack_url).query))
        assert 0 <= int(animal032_attack_query["d"]) < 8
        assert 0 <= int(animal032_attack_query["f"]) < 10
        animal032_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal032_attack_url),
        )
        assert animal032_attack_sheet["status"] == 200, animal032_attack_sheet
        assert animal032_attack_sheet["content_type"] == "image/png", (
            animal032_attack_sheet
        )
        assert animal032_attack_sheet["cache_control"] == "no-cache", (
            animal032_attack_sheet
        )
        assert (
            animal032_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal032-attack-v2"][1]
        ), animal032_attack_sheet
        report["animal032_attack_sheet"] = animal032_attack_sheet

        # Arrange: detach the starter pet before replacing the combat bamboo
        # viper with the ordinary one-HP reward fixture. This prevents pet
        # combat from racing the player's authoritative lethal action; the
        # browser does not set an action, direction, frame, position, or URL.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal032_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL032_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL032_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/竹叶青.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal032_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal032_death_arranged"] = arranged_animal032_death

        # Assert: before the lethal action, the ordinary living Wuyi Mountain
        # consumer naturally projects the complete V2 standing atlas. The
        # browser does not set action, direction, frame, or sprite URL.
        animal032_stand_url = arranged_animal032_death["target"]["render_intent"][
            "requested_url"
        ]
        assert (
            "/sprite/" + expected_sheet_id("animal032-stand-v2") + "?"
            in animal032_stand_url
        ), arranged_animal032_death
        assert "asset-revision=3" in animal032_stand_url
        animal032_stand_query = dict(parse_qsl(urlsplit(animal032_stand_url).query))
        assert 0 <= int(animal032_stand_query["d"]) < 8
        assert 0 <= int(animal032_stand_query["f"]) < 10
        animal032_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal032_stand_url),
        )
        assert animal032_stand_sheet["status"] == 200, animal032_stand_sheet
        assert animal032_stand_sheet["content_type"] == "image/png", (
            animal032_stand_sheet
        )
        assert animal032_stand_sheet["cache_control"] == "no-cache", (
            animal032_stand_sheet
        )
        assert (
            animal032_stand_sheet["sha256"] == EXPECTED_ASSETS["animal032-stand-v2"][1]
        ), animal032_stand_sheet
        report["animal032_stand_sheet"] = animal032_stand_sheet

        # Act: kill the real source-backed bamboo viper through the ordinary
        # FlatBuffers player basic-attack path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal032_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal032_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal032_death_action"]["result"] == "killed", report[
            "animal032_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL032_NAME)
            + "&&t.chr_file==='/char/地图/华东/武夷山/竹叶青.chr'"
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal032-death-v2") + "?")
            + ");})()"
        )

        # Assert: the natural death request addresses one of the five source
        # frames and resolves the exact installed V2 atlas through the mutable
        # no-cache actor endpoint.
        report["animal032_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal032_death_url = report["animal032_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal032_death_url
        animal032_death_query = dict(parse_qsl(urlsplit(animal032_death_url).query))
        assert 0 <= int(animal032_death_query["d"]) < 8
        assert 0 <= int(animal032_death_query["f"]) < 5
        animal032_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal032_death_url),
        )
        assert animal032_death_sheet["status"] == 200, animal032_death_sheet
        assert animal032_death_sheet["content_type"] == "image/png", (
            animal032_death_sheet
        )
        assert animal032_death_sheet["cache_control"] == "no-cache", (
            animal032_death_sheet
        )
        assert (
            animal032_death_sheet["sha256"] == EXPECTED_ASSETS["animal032-death-v2"][1]
        ), animal032_death_sheet
        report["animal032_death_sheet"] = animal032_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal032_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: move through ordinary collision-checked ground input before
        # installing the canonical passive mantis consumer. The browser does
        # not assign the actor action, direction, frame, position, or URL.
        animal033_fixture_ground = click_clear_ground(browser)
        report["animal033_fixture_click"] = animal033_fixture_ground["viewport"]
        report["animal033_fixture_ground"] = animal033_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL033_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase. This binds the
        # complete running atlas to the canonical Animal033 consumer before
        # it reaches attack range; the browser does not set motion or a URL.
        report["animal033_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL033_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/动物/033.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal033-run-v2") + "?")
            + ")",
        )
        animal033_run_url = report["animal033_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal033_run_url
        animal033_run_query = dict(parse_qsl(urlsplit(animal033_run_url).query))
        assert animal033_run_query["fw"] == "240"
        assert animal033_run_query["fh"] == "180"
        assert animal033_run_query["cols"] == "10"
        assert animal033_run_query["rows"] == "8"
        assert 0 <= int(animal033_run_query["d"]) < 8
        assert 0 <= int(animal033_run_query["f"]) < 10
        animal033_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal033_run_url),
        )
        assert animal033_run_sheet["status"] == 200, animal033_run_sheet
        assert animal033_run_sheet["content_type"] == "image/png", animal033_run_sheet
        assert animal033_run_sheet["cache_control"] == "no-cache", animal033_run_sheet
        assert (
            animal033_run_sheet["sha256"] == EXPECTED_ASSETS["animal033-run-v2"][1]
        ), animal033_run_sheet
        report["animal033_run_sheet"] = animal033_run_sheet

        # Act: wait for server-owned combat AI to close range and naturally
        # project the source-backed Animal033 attack through its canonical CHR.
        report["animal033_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL033_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/动物/033.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal033-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the ten canonical
        # frames and resolves the exact installed V2 atlas through the mutable
        # no-cache actor endpoint.
        animal033_attack_url = report["animal033_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal033_attack_url
        animal033_attack_query = dict(parse_qsl(urlsplit(animal033_attack_url).query))
        assert 0 <= int(animal033_attack_query["d"]) < 8
        assert 0 <= int(animal033_attack_query["f"]) < 10
        animal033_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal033_attack_url),
        )
        assert animal033_attack_sheet["status"] == 200, animal033_attack_sheet
        assert animal033_attack_sheet["content_type"] == "image/png", (
            animal033_attack_sheet
        )
        assert animal033_attack_sheet["cache_control"] == "no-cache", (
            animal033_attack_sheet
        )
        assert (
            animal033_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal033-attack-v2"][1]
        ), animal033_attack_sheet
        report["animal033_attack_sheet"] = animal033_attack_sheet

        # Arrange: detach the starter pet so only the player's authoritative
        # basic attack can kill the one-HP canonical Animal033 consumer.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal033_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL033_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL033_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/动物/033.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        animal033_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal033_death_arranged"] = animal033_death_arranged

        # Act: use the ordinary server-owned basic attack route. The harness
        # never assigns the death action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal033_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal033_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal033_death_action"]["result"] == "killed", report[
            "animal033_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL033_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/动物/033.chr'"
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal033-death-v2") + "?")
            + ");})()"
        )

        # Assert: the natural request uses the canonical 8x10 geometry and the
        # mutable actor endpoint serves the exact installed V2 atlas.
        report["animal033_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal033_death_url = report["animal033_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal033_death_url
        animal033_death_query = dict(parse_qsl(urlsplit(animal033_death_url).query))
        assert animal033_death_query["fw"] == "240"
        assert animal033_death_query["fh"] == "180"
        assert animal033_death_query["cols"] == "10"
        assert animal033_death_query["rows"] == "8"
        assert 0 <= int(animal033_death_query["d"]) < 8
        assert 0 <= int(animal033_death_query["f"]) < 10
        animal033_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal033_death_url),
        )
        assert animal033_death_sheet["status"] == 200, animal033_death_sheet
        assert animal033_death_sheet["content_type"] == "image/png", (
            animal033_death_sheet
        )
        assert animal033_death_sheet["cache_control"] == "no-cache", (
            animal033_death_sheet
        )
        assert (
            animal033_death_sheet["sha256"] == EXPECTED_ASSETS["animal033-death-v2"][1]
        ), animal033_death_sheet
        report["animal033_death_sheet"] = animal033_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal033_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: install the source-backed 武陵源赤蜈蚣 through the ordinary
        # non-combat actor preview. The browser does not assign its action,
        # direction, frame, position, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + ANIMAL034_TEMPLATE)
            + ");true"
        )

        # Act: observe the authoritative idle projection before any combat
        # command is issued.
        report["animal034_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL034_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/赤蜈蚣.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal034-stand-v2") + "?")
            + ")",
        )

        # Assert: the natural idle request addresses one of the nine source
        # frames and resolves the exact installed V2 atlas.
        animal034_stand_url = report["animal034_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal034_stand_url
        animal034_stand_query = dict(parse_qsl(urlsplit(animal034_stand_url).query))
        assert animal034_stand_query["fw"] == "240"
        assert animal034_stand_query["fh"] == "180"
        assert animal034_stand_query["cols"] == "9"
        assert animal034_stand_query["rows"] == "8"
        assert 0 <= int(animal034_stand_query["d"]) < 8
        assert 0 <= int(animal034_stand_query["f"]) < 9
        animal034_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal034_stand_url),
        )
        assert animal034_stand_sheet["status"] == 200, animal034_stand_sheet
        assert animal034_stand_sheet["content_type"] == "image/png", (
            animal034_stand_sheet
        )
        assert animal034_stand_sheet["cache_control"] == "no-cache", (
            animal034_stand_sheet
        )
        assert (
            animal034_stand_sheet["sha256"] == EXPECTED_ASSETS["animal034-stand-v2"][1]
        ), animal034_stand_sheet
        report["animal034_stand_sheet"] = animal034_stand_sheet

        # Arrange: move through ordinary collision-checked ground input before
        # replacing the corpse with the source-backed 武陵源赤蜈蚣. The
        # browser does not assign its action, direction, frame, position, or
        # sprite URL.
        animal034_fixture_ground = click_clear_ground(browser)
        report["animal034_fixture_click"] = animal034_fixture_ground["viewport"]
        report["animal034_fixture_ground"] = animal034_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL034_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase while the actor
        # closes range. The browser does not assign motion or a sprite URL.
        report["animal034_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL034_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/赤蜈蚣.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal034-run-v2") + "?")
            + ")",
        )

        # Assert: the naturally selected run request addresses one of the nine
        # source frames and resolves the exact installed V2 atlas.
        animal034_run_url = report["animal034_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal034_run_url
        animal034_run_query = dict(parse_qsl(urlsplit(animal034_run_url).query))
        assert animal034_run_query["fw"] == "240"
        assert animal034_run_query["fh"] == "180"
        assert animal034_run_query["cols"] == "9"
        assert animal034_run_query["rows"] == "8"
        assert 0 <= int(animal034_run_query["d"]) < 8
        assert 0 <= int(animal034_run_query["f"]) < 9
        animal034_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal034_run_url),
        )
        assert animal034_run_sheet["status"] == 200, animal034_run_sheet
        assert animal034_run_sheet["content_type"] == "image/png", animal034_run_sheet
        assert animal034_run_sheet["cache_control"] == "no-cache", animal034_run_sheet
        assert (
            animal034_run_sheet["sha256"] == EXPECTED_ASSETS["animal034-run-v2"][1]
        ), animal034_run_sheet
        report["animal034_run_sheet"] = animal034_run_sheet

        # Act: let the same ordinary server-owned combat AI finish approaching
        # the equipped pet and naturally project the canonical attack action.
        report["animal034_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL034_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/赤蜈蚣.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal034-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the nine canonical
        # frames and the mutable actor endpoint serves the exact installed V2
        # atlas.
        animal034_attack_url = report["animal034_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal034_attack_url
        animal034_attack_query = dict(parse_qsl(urlsplit(animal034_attack_url).query))
        assert animal034_attack_query["fw"] == "240"
        assert animal034_attack_query["fh"] == "180"
        assert animal034_attack_query["cols"] == "9"
        assert animal034_attack_query["rows"] == "8"
        assert 0 <= int(animal034_attack_query["d"]) < 8
        assert 0 <= int(animal034_attack_query["f"]) < 9
        animal034_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal034_attack_url),
        )
        assert animal034_attack_sheet["status"] == 200, animal034_attack_sheet
        assert animal034_attack_sheet["content_type"] == "image/png", (
            animal034_attack_sheet
        )
        assert animal034_attack_sheet["cache_control"] == "no-cache", (
            animal034_attack_sheet
        )
        assert (
            animal034_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal034-attack-v2"][1]
        ), animal034_attack_sheet
        report["animal034_attack_sheet"] = animal034_attack_sheet

        # Arrange: install the source-backed 桐柏山蜥蜴 through the ordinary
        # non-combat actor preview. The browser does not assign its action,
        # direction, frame, position, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + ANIMAL035_TEMPLATE)
            + ");true"
        )

        # Act: observe the authoritative idle projection before any combat
        # command is issued.
        report["animal035_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL035_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/桐柏山/蜥蜴.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal035-stand-v2") + "?")
            + ")",
        )

        # Assert: the natural idle request addresses one of the ten canonical
        # frames and resolves the exact installed V2 atlas.
        animal035_stand_url = report["animal035_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal035_stand_url
        animal035_stand_query = dict(parse_qsl(urlsplit(animal035_stand_url).query))
        assert animal035_stand_query["fw"] == "240"
        assert animal035_stand_query["fh"] == "180"
        assert animal035_stand_query["cols"] == "10"
        assert animal035_stand_query["rows"] == "8"
        assert 0 <= int(animal035_stand_query["d"]) < 8
        assert 0 <= int(animal035_stand_query["f"]) < 10
        animal035_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal035_stand_url),
        )
        assert animal035_stand_sheet["status"] == 200, animal035_stand_sheet
        assert animal035_stand_sheet["content_type"] == "image/png", (
            animal035_stand_sheet
        )
        assert animal035_stand_sheet["cache_control"] == "no-cache", (
            animal035_stand_sheet
        )
        assert (
            animal035_stand_sheet["sha256"] == EXPECTED_ASSETS["animal035-stand-v2"][1]
        ), animal035_stand_sheet
        report["animal035_stand_sheet"] = animal035_stand_sheet

        # Arrange: move through ordinary collision-checked ground input before
        # replacing the actor with the canonical 桐柏山蜥蜴. The browser does
        # not assign its action, direction, frame, position, or sprite URL.
        animal035_fixture_ground = click_clear_ground(browser)
        report["animal035_fixture_click"] = animal035_fixture_ground["viewport"]
        report["animal035_fixture_ground"] = animal035_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL035_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase while the actor
        # closes range. The browser does not assign motion or a sprite URL.
        report["animal035_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL035_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/桐柏山/蜥蜴.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal035-run-v2") + "?")
            + ")",
        )

        # Assert: the naturally selected run request addresses one of the ten
        # source frames and resolves the exact installed V2 atlas.
        animal035_run_url = report["animal035_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal035_run_url
        animal035_run_query = dict(parse_qsl(urlsplit(animal035_run_url).query))
        assert animal035_run_query["fw"] == "240"
        assert animal035_run_query["fh"] == "180"
        assert animal035_run_query["cols"] == "10"
        assert animal035_run_query["rows"] == "8"
        assert 0 <= int(animal035_run_query["d"]) < 8
        assert 0 <= int(animal035_run_query["f"]) < 10
        animal035_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal035_run_url),
        )
        assert animal035_run_sheet["status"] == 200, animal035_run_sheet
        assert animal035_run_sheet["content_type"] == "image/png", animal035_run_sheet
        assert animal035_run_sheet["cache_control"] == "no-cache", animal035_run_sheet
        assert (
            animal035_run_sheet["sha256"] == EXPECTED_ASSETS["animal035-run-v2"][1]
        ), animal035_run_sheet
        report["animal035_run_sheet"] = animal035_run_sheet

        # Act: let the same ordinary server-owned combat AI finish approaching
        # the equipped pet and naturally project the canonical attack action.
        report["animal035_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL035_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/桐柏山/蜥蜴.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal035-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the ten canonical
        # frames and the mutable endpoint serves the exact installed V2 atlas.
        animal035_attack_url = report["animal035_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal035_attack_url
        animal035_attack_query = dict(parse_qsl(urlsplit(animal035_attack_url).query))
        assert animal035_attack_query["fw"] == "240"
        assert animal035_attack_query["fh"] == "180"
        assert animal035_attack_query["cols"] == "10"
        assert animal035_attack_query["rows"] == "8"
        assert 0 <= int(animal035_attack_query["d"]) < 8
        assert 0 <= int(animal035_attack_query["f"]) < 10
        animal035_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal035_attack_url),
        )
        assert animal035_attack_sheet["status"] == 200, animal035_attack_sheet
        assert animal035_attack_sheet["content_type"] == "image/png", (
            animal035_attack_sheet
        )
        assert animal035_attack_sheet["cache_control"] == "no-cache", (
            animal035_attack_sheet
        )
        assert (
            animal035_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal035-attack-v2"][1]
        ), animal035_attack_sheet
        report["animal035_attack_sheet"] = animal035_attack_sheet

        # Arrange: detach the starter pet before replacing the combat actor
        # with the same canonical 蜥蜴 at one HP. This prevents a queued pet
        # strike from racing the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal035_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL035_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL035_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/桐柏山/蜥蜴.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal035_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal035_death_arranged"] = arranged_animal035_death

        # Act: kill the source-backed one-HP consumer through the ordinary
        # player basic-attack command. The browser does not set its action,
        # direction, frame, position, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal035_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal035_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal035_death_action"]["result"] == "killed", report[
            "animal035_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL035_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal035-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse requests one of the exact 80
        # source frames and the mutable endpoint serves the installed V2 atlas.
        report["animal035_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal035_death_url = report["animal035_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal035_death_url
        animal035_death_query = dict(parse_qsl(urlsplit(animal035_death_url).query))
        assert animal035_death_query["fw"] == "240"
        assert animal035_death_query["fh"] == "180"
        assert animal035_death_query["cols"] == "10"
        assert animal035_death_query["rows"] == "8"
        assert 0 <= int(animal035_death_query["d"]) < 8
        assert 0 <= int(animal035_death_query["f"]) < 10
        animal035_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal035_death_url),
        )
        assert animal035_death_sheet["status"] == 200, animal035_death_sheet
        assert animal035_death_sheet["content_type"] == "image/png", (
            animal035_death_sheet
        )
        assert animal035_death_sheet["cache_control"] == "no-cache", (
            animal035_death_sheet
        )
        assert (
            animal035_death_sheet["sha256"] == EXPECTED_ASSETS["animal035-death-v2"][1]
        ), animal035_death_sheet
        report["animal035_death_sheet"] = animal035_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal035_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: move through ordinary collision-checked ground input before
        # replacing the corpse with the canonical 武陵源野蝎子. The server's
        # normal combat AI owns its approach and attack; the browser does not
        # assign an action, direction, frame, position, or sprite URL.
        animal036_fixture_ground = click_clear_ground(browser)
        report["animal036_fixture_click"] = animal036_fixture_ground["viewport"]
        report["animal036_fixture_ground"] = animal036_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL036_TEMPLATE)
            + ");true"
        )

        # Act: first observe the server-owned 野蝎子 closing range through its
        # canonical running action. The browser does not choose its movement,
        # direction, frame, position, or sprite URL.
        report["animal036_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL036_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/野蝎子.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal036-run-v2") + "?")
            + ")",
        )

        # Assert: the natural running request addresses one of the exact 80
        # source frames and the mutable endpoint serves the installed V2 atlas.
        animal036_run_url = report["animal036_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal036_run_url
        animal036_run_query = dict(parse_qsl(urlsplit(animal036_run_url).query))
        assert animal036_run_query["fw"] == "240"
        assert animal036_run_query["fh"] == "180"
        assert animal036_run_query["cols"] == "10"
        assert animal036_run_query["rows"] == "8"
        assert 0 <= int(animal036_run_query["d"]) < 8
        assert 0 <= int(animal036_run_query["f"]) < 10
        animal036_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal036_run_url),
        )
        assert animal036_run_sheet["status"] == 200, animal036_run_sheet
        assert animal036_run_sheet["content_type"] == "image/png", animal036_run_sheet
        assert animal036_run_sheet["cache_control"] == "no-cache", animal036_run_sheet
        assert (
            animal036_run_sheet["sha256"] == EXPECTED_ASSETS["animal036-run-v2"][1]
        ), animal036_run_sheet
        report["animal036_run_sheet"] = animal036_run_sheet

        # Act: wait for the authoritative 野蝎子 to close range and naturally
        # select the source-backed attack projection.
        report["animal036_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL036_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/野蝎子.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal036-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the exact source frames
        # and the mutable endpoint serves the installed V2 atlas bytes.
        animal036_attack_url = report["animal036_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal036_attack_url
        animal036_attack_query = dict(parse_qsl(urlsplit(animal036_attack_url).query))
        assert animal036_attack_query["fw"] == "240"
        assert animal036_attack_query["fh"] == "180"
        assert animal036_attack_query["cols"] == "10"
        assert animal036_attack_query["rows"] == "8"
        assert 0 <= int(animal036_attack_query["d"]) < 8
        assert 0 <= int(animal036_attack_query["f"]) < 10
        animal036_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal036_attack_url),
        )
        assert animal036_attack_sheet["status"] == 200, animal036_attack_sheet
        assert animal036_attack_sheet["content_type"] == "image/png", (
            animal036_attack_sheet
        )
        assert animal036_attack_sheet["cache_control"] == "no-cache", (
            animal036_attack_sheet
        )
        assert (
            animal036_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal036-attack-v2"][1]
        ), animal036_attack_sheet
        report["animal036_attack_sheet"] = animal036_attack_sheet

        # Arrange: detach the starter pet before replacing the attacking
        # 野蝎子 with the same canonical consumer at one HP. This prevents a
        # queued pet strike from racing the player's authoritative lethal hit.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal036_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL036_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL036_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武陵源/野蝎子.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal036_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal036_death_arranged"] = arranged_animal036_death

        # Act: kill the one-HP source-backed consumer through the ordinary
        # basic-attack command. The browser never sets its action, direction,
        # frame, position, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal036_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal036_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal036_death_action"]["result"] == "killed", report[
            "animal036_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL036_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal036-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse addresses one of the exact
        # 80 source frames and serves the installed source-proven V2 atlas.
        report["animal036_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal036_death_url = report["animal036_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal036_death_url
        animal036_death_query = dict(parse_qsl(urlsplit(animal036_death_url).query))
        assert animal036_death_query["fw"] == "240"
        assert animal036_death_query["fh"] == "180"
        assert animal036_death_query["cols"] == "10"
        assert animal036_death_query["rows"] == "8"
        assert 0 <= int(animal036_death_query["d"]) < 8
        assert 0 <= int(animal036_death_query["f"]) < 10
        animal036_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal036_death_url),
        )
        assert animal036_death_sheet["status"] == 200, animal036_death_sheet
        assert animal036_death_sheet["content_type"] == "image/png", (
            animal036_death_sheet
        )
        assert animal036_death_sheet["cache_control"] == "no-cache", (
            animal036_death_sheet
        )
        assert (
            animal036_death_sheet["sha256"] == EXPECTED_ASSETS["animal036-death-v2"][1]
        ), animal036_death_sheet
        report["animal036_death_sheet"] = animal036_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal036_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: move through ordinary collision-checked ground input before
        # replacing the corpse with the canonical 仙霞岭秘道雪貂. The server's
        # combat AI owns its approach and attack; the browser does not assign
        # an action, direction, frame, position, or sprite URL.
        animal037_fixture_ground = click_clear_ground(browser)
        report["animal037_fixture_click"] = animal037_fixture_ground["viewport"]
        report["animal037_fixture_ground"] = animal037_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL037_TEMPLATE)
            + ");true"
        )

        # Act: wait for the authoritative 雪貂 to close range and naturally
        # select the source-backed attack projection.
        report["animal037_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL037_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/仙霞岭秘道/雪貂.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal037-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the exact 80 source
        # frames and the mutable endpoint serves the installed V2 atlas bytes.
        animal037_attack_url = report["animal037_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal037_attack_url
        animal037_attack_query = dict(parse_qsl(urlsplit(animal037_attack_url).query))
        assert animal037_attack_query["fw"] == "240"
        assert animal037_attack_query["fh"] == "180"
        assert animal037_attack_query["cols"] == "10"
        assert animal037_attack_query["rows"] == "8"
        assert 0 <= int(animal037_attack_query["d"]) < 8
        assert 0 <= int(animal037_attack_query["f"]) < 10
        animal037_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal037_attack_url),
        )
        assert animal037_attack_sheet["status"] == 200, animal037_attack_sheet
        assert animal037_attack_sheet["content_type"] == "image/png", (
            animal037_attack_sheet
        )
        assert animal037_attack_sheet["cache_control"] == "no-cache", (
            animal037_attack_sheet
        )
        assert (
            animal037_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal037-attack-v2"][1]
        ), animal037_attack_sheet
        report["animal037_attack_sheet"] = animal037_attack_sheet

        # Arrange: detach the starter pet before replacing the attacking
        # 雪貂 with the same canonical consumer at one HP. This prevents a
        # queued pet strike from racing the player's authoritative lethal hit.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal037_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL037_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL037_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/仙霞岭秘道/雪貂.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal037-stand-v2") + "?")
            + ");})()"
        )
        report["animal037_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal037_stand_url = report["animal037_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal037_stand_url
        animal037_stand_query = dict(parse_qsl(urlsplit(animal037_stand_url).query))
        assert animal037_stand_query["fw"] == "240"
        assert animal037_stand_query["fh"] == "180"
        assert animal037_stand_query["cols"] == "10"
        assert animal037_stand_query["rows"] == "8"
        assert 0 <= int(animal037_stand_query["d"]) < 8
        assert 0 <= int(animal037_stand_query["f"]) < 10
        animal037_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal037_stand_url),
        )
        assert animal037_stand_sheet["status"] == 200, animal037_stand_sheet
        assert animal037_stand_sheet["content_type"] == "image/png", (
            animal037_stand_sheet
        )
        assert animal037_stand_sheet["cache_control"] == "no-cache", (
            animal037_stand_sheet
        )
        assert (
            animal037_stand_sheet["sha256"] == EXPECTED_ASSETS["animal037-stand-v2"][1]
        ), animal037_stand_sheet
        report["animal037_stand_sheet"] = animal037_stand_sheet
        arranged_animal037_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal037_death_arranged"] = arranged_animal037_death

        # Act: kill the one-HP source-backed consumer through the ordinary
        # basic-attack command. The browser never sets its action, direction,
        # frame, position, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal037_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal037_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal037_death_action"]["result"] == "killed", report[
            "animal037_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL037_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal037-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse addresses one of the exact
        # 80 source frames and serves the installed source-proven V2 atlas.
        report["animal037_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal037_death_url = report["animal037_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal037_death_url
        animal037_death_query = dict(parse_qsl(urlsplit(animal037_death_url).query))
        assert animal037_death_query["fw"] == "240"
        assert animal037_death_query["fh"] == "180"
        assert animal037_death_query["cols"] == "10"
        assert animal037_death_query["rows"] == "8"
        assert 0 <= int(animal037_death_query["d"]) < 8
        assert 0 <= int(animal037_death_query["f"]) < 10
        animal037_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal037_death_url),
        )
        assert animal037_death_sheet["status"] == 200, animal037_death_sheet
        assert animal037_death_sheet["content_type"] == "image/png", (
            animal037_death_sheet
        )
        assert animal037_death_sheet["cache_control"] == "no-cache", (
            animal037_death_sheet
        )
        assert (
            animal037_death_sheet["sha256"] == EXPECTED_ASSETS["animal037-death-v2"][1]
        ), animal037_death_sheet
        report["animal037_death_sheet"] = animal037_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal037_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: after the independent death assertion, replace the actor
        # and engage it with the starter pet beyond attack range. Running this
        # last prevents an already queued pet hit from racing the one-HP death
        # fixture that precedes it.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + NPC001_TEMPLATE)
            + ");true"
        )

        # Act: wait for the ordinary server-owned motion/action projection.
        report["npc001_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==='焦二'&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc001-run-v2") + "?")
            + ")",
        )

        # Assert: the requested sheet of that moving actor is exactly the
        # source-proven V2 atlas selected by the immutable ledger.
        assert (
            "asset-revision=3"
            in report["npc001_run_consumer"]["render_intent"]["requested_url"]
        )
        npc001_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc001_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc001_run_sheet["status"] == 200, npc001_run_sheet
        assert npc001_run_sheet["content_type"] == "image/png", npc001_run_sheet
        assert npc001_run_sheet["cache_control"] == "no-cache", npc001_run_sheet
        assert npc001_run_sheet["sha256"] == EXPECTED_ASSETS["npc001-run-v2"][1], (
            npc001_run_sheet
        )
        report["npc001_run_sheet"] = npc001_run_sheet

        # Arrange: use a real source consumer of /Char/人物/002.chr and let
        # server-owned combat AI engage the starter pet. This proves the
        # selected atlas through an ordinary monster attack, not a bare fetch.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + NPC002_TEMPLATE)
            + ");true"
        )

        # Act: first observe the ordinary server-owned chase before the actor
        # reaches attack range. This binds the newly selected NPC002 running
        # atlas to a real /Char/人物/002.chr consumer rather than a bare fetch.
        report["npc002_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==='烟馆打手'&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc002-run-v2") + "?")
            + ")",
        )

        # Assert: the live moving actor resolves the exact source-proven V2
        # running atlas through the mutable sheet endpoint.
        assert (
            "asset-revision=3"
            in report["npc002_run_consumer"]["render_intent"]["requested_url"]
        )
        npc002_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc002_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc002_run_sheet["status"] == 200, npc002_run_sheet
        assert npc002_run_sheet["content_type"] == "image/png", npc002_run_sheet
        assert npc002_run_sheet["cache_control"] == "no-cache", npc002_run_sheet
        assert npc002_run_sheet["sha256"] == EXPECTED_ASSETS["npc002-run-v2"][1], (
            npc002_run_sheet
        )
        report["npc002_run_sheet"] = npc002_run_sheet

        # Act: wait for the source actor to close range and enter its normal
        # authoritative attack projection.
        report["npc002_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==='烟馆打手'&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("npc002-attack-v2-with-original-direction")
                + "?"
            )
            + ")",
        )

        # Assert: the attacking consumer resolves the completion-partial V2
        # atlas (seven generated directions plus canonical direction 5).
        assert (
            "asset-revision=3"
            in report["npc002_attack_consumer"]["render_intent"]["requested_url"]
        )
        npc002_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc002_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc002_attack_sheet["status"] == 200, npc002_attack_sheet
        assert npc002_attack_sheet["content_type"] == "image/png", npc002_attack_sheet
        assert npc002_attack_sheet["cache_control"] == "no-cache", npc002_attack_sheet
        assert (
            npc002_attack_sheet["sha256"]
            == EXPECTED_ASSETS["npc002-attack-v2-with-original-direction"][1]
        ), npc002_attack_sheet
        report["npc002_attack_sheet"] = npc002_attack_sheet

        # Arrange: replace the NPC002 combat fixture with an ordinary source
        # consumer of the NPC003 run and attack actions. The server-owned
        # pet-combat route drives it without forcing a client render state.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + NPC003_TEMPLATE)
            + ");true"
        )

        # Act: observe the ordinary server-owned chase before the NPC003 actor
        # reaches attack range.
        report["npc003_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==='张大头'&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc003-run-v2") + "?")
            + ")",
        )

        # Assert: the live moving source consumer resolves the exact promoted
        # NPC003 running atlas through the mutable sheet endpoint.
        assert (
            "asset-revision=3"
            in report["npc003_run_consumer"]["render_intent"]["requested_url"]
        )
        npc003_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc003_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc003_run_sheet["status"] == 200, npc003_run_sheet
        assert npc003_run_sheet["content_type"] == "image/png", npc003_run_sheet
        assert npc003_run_sheet["cache_control"] == "no-cache", npc003_run_sheet
        assert npc003_run_sheet["sha256"] == EXPECTED_ASSETS["npc003-run-v2"][1], (
            npc003_run_sheet
        )
        report["npc003_run_sheet"] = npc003_run_sheet

        # Act: observe the authoritative source actor enter its normal attack
        # projection against the restored starter pet.
        report["npc003_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==='张大头'&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc003-attack-v2") + "?")
            + ")",
        )

        # Assert: the live attacking consumer resolves the exact source-bound
        # V2 atlas through the mutable sheet endpoint.
        assert (
            "asset-revision=3"
            in report["npc003_attack_consumer"]["render_intent"]["requested_url"]
        )
        npc003_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc003_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc003_attack_sheet["status"] == 200, npc003_attack_sheet
        assert npc003_attack_sheet["content_type"] == "image/png", npc003_attack_sheet
        assert npc003_attack_sheet["cache_control"] == "no-cache", npc003_attack_sheet
        assert (
            npc003_attack_sheet["sha256"] == EXPECTED_ASSETS["npc003-attack-v2"][1]
        ), npc003_attack_sheet
        report["npc003_attack_sheet"] = npc003_attack_sheet

        # Arrange: replace NPC003 with an ordinary source consumer of
        # /Char/人物/004.chr. The server-owned pet-combat route drives the
        # attack; the client does not force a render action.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + NPC004_TEMPLATE)
            + ");true"
        )

        # Act: observe the ordinary server-owned NPC004 chase before it reaches
        # attack range. This is the real movement consumer; the client does not
        # force a render action.
        report["npc004_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(NPC004_NAME)
            + "&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc004-run-v2") + "?")
            + ")",
        )

        # Assert: the live moving NPC004 source consumer resolves the exact
        # promoted run atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["npc004_run_consumer"]["render_intent"]["requested_url"]
        )
        npc004_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc004_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc004_run_sheet["status"] == 200, npc004_run_sheet
        assert npc004_run_sheet["content_type"] == "image/png", npc004_run_sheet
        assert npc004_run_sheet["cache_control"] == "no-cache", npc004_run_sheet
        assert npc004_run_sheet["sha256"] == EXPECTED_ASSETS["npc004-run-v2"][1], (
            npc004_run_sheet
        )
        report["npc004_run_sheet"] = npc004_run_sheet

        # Act: observe the authoritative NPC004 attack projection against the
        # equipped starter pet after the ordinary chase.
        report["npc004_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(NPC004_NAME)
            + "&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc004-attack-v2") + "?")
            + ")",
        )

        # Assert: the live attacking NPC004 consumer resolves the exact newly
        # promoted V2 atlas through the mutable sheet endpoint.
        assert (
            0
            < report["npc004_attack_consumer"]["source_hp"]
            < report["npc004_attack_consumer"]["hp_max"]
        ), report["npc004_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["npc004_attack_consumer"]["render_intent"]["requested_url"]
        )
        npc004_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc004_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc004_attack_sheet["status"] == 200, npc004_attack_sheet
        assert npc004_attack_sheet["content_type"] == "image/png", npc004_attack_sheet
        assert npc004_attack_sheet["cache_control"] == "no-cache", npc004_attack_sheet
        assert (
            npc004_attack_sheet["sha256"] == EXPECTED_ASSETS["npc004-attack-v2"][1]
        ), npc004_attack_sheet
        report["npc004_attack_sheet"] = npc004_attack_sheet

        # Arrange: replace NPC004 with an ordinary source consumer of
        # /Char/人物/005.chr while the restored starter pet remains equipped.
        # The server-owned pet-combat route must make 衡山匪王 chase; the
        # client never forces a render action.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + NPC005_TEMPLATE)
            + ");true"
        )

        # Act: observe the authoritative NPC005 movement projection before it
        # reaches the pet and changes to its attack action.
        report["npc005_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(NPC005_NAME)
            + "&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc005-run-v2") + "?")
            + ")",
        )

        # Assert: the exact 衡山匪王 movement consumer resolves the promoted
        # source-proven V2 atlas through the mutable no-cache sheet endpoint.
        assert (
            "asset-revision=3"
            in report["npc005_run_consumer"]["render_intent"]["requested_url"]
        )
        npc005_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc005_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc005_run_sheet["status"] == 200, npc005_run_sheet
        assert npc005_run_sheet["content_type"] == "image/png", npc005_run_sheet
        assert npc005_run_sheet["cache_control"] == "no-cache", npc005_run_sheet
        assert npc005_run_sheet["sha256"] == EXPECTED_ASSETS["npc005-run-v2"][1], (
            npc005_run_sheet
        )
        report["npc005_run_sheet"] = npc005_run_sheet

        # Arrange: replace NPC005 with the canonical 树精 consumer of
        # /Npc/任务/001攻击.Img while the starter pet remains equipped. The
        # ordinary server-owned pet-combat route must choose and drive the
        # attack; the client never forces an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + TASK001_TEMPLATE)
            + ");true"
        )

        # Act: observe the server-owned tree-spirit chase before it reaches
        # the equipped pet. The test does not force either the action name or
        # the sprite URL; both must come from the authoritative projection.
        report["task001_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK001_NAME)
            + "&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task001-run-v2") + "?")
            + ")",
        )

        # Assert: the live canonical tree-spirit movement consumer resolves
        # the promoted source-proven V2 atlas through the mutable endpoint.
        assert (
            "asset-revision=3"
            in report["task001_run_consumer"]["render_intent"]["requested_url"]
        )
        task001_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task001_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task001_run_sheet["status"] == 200, task001_run_sheet
        assert task001_run_sheet["content_type"] == "image/png", task001_run_sheet
        assert task001_run_sheet["cache_control"] == "no-cache", task001_run_sheet
        assert task001_run_sheet["sha256"] == EXPECTED_ASSETS["task001-run-v2"][1], (
            task001_run_sheet
        )
        report["task001_run_sheet"] = task001_run_sheet

        # Act: wait for the authoritative tree-spirit attack projection after
        # it has naturally reached the equipped pet.
        report["task001_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK001_NAME)
            + "&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task001-attack-v2") + "?")
            + ")",
        )

        # Assert: a live, damaged source consumer resolves the exact promoted
        # V2 atlas through the mutable no-cache sheet endpoint.
        assert (
            0
            < report["task001_attack_consumer"]["source_hp"]
            < report["task001_attack_consumer"]["hp_max"]
        ), report["task001_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["task001_attack_consumer"]["render_intent"]["requested_url"]
        )
        task001_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task001_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task001_attack_sheet["status"] == 200, task001_attack_sheet
        assert task001_attack_sheet["content_type"] == "image/png", task001_attack_sheet
        assert task001_attack_sheet["cache_control"] == "no-cache", task001_attack_sheet
        assert (
            task001_attack_sheet["sha256"] == EXPECTED_ASSETS["task001-attack-v2"][1]
        ), task001_attack_sheet
        report["task001_attack_sheet"] = task001_attack_sheet

        # Arrange: replace Task001 with an ordinary canonical 赵虎 actor before
        # combat. The server-owned preview actor must naturally project the
        # Task003 standing action; the client does not force an action or URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + TASK003_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK003_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task003-stand-v2") + "?")
            + ");})()"
        )

        # Assert: the live canonical 赵虎 standing consumer resolves the exact
        # promoted Task003 V2 atlas through the mutable no-cache endpoint.
        report["task003_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["task003_stand_consumer"]["render_intent"]["requested_url"]
        )
        task003_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task003_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task003_stand_sheet["status"] == 200, task003_stand_sheet
        assert task003_stand_sheet["content_type"] == "image/png", task003_stand_sheet
        assert task003_stand_sheet["cache_control"] == "no-cache", task003_stand_sheet
        assert (
            task003_stand_sheet["sha256"] == EXPECTED_ASSETS["task003-stand-v2"][1]
        ), task003_stand_sheet
        report["task003_stand_sheet"] = task003_stand_sheet

        # Act: replace the idle Task003 consumer through the ordinary
        # server-owned pet-combat route while the starter pet remains equipped.
        # The server must now choose attack without a client-forced action.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + TASK003_TEMPLATE)
            + ");true"
        )

        # Assert: before reaching the starter pet, the ordinary server-owned
        # pursuit naturally selects the promoted Task003 running sheet.
        report["task003_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK003_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task003-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["task003_run_consumer"]["render_intent"]["requested_url"]
        )
        task003_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task003_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task003_run_sheet["status"] == 200, task003_run_sheet
        assert task003_run_sheet["content_type"] == "image/png", task003_run_sheet
        assert task003_run_sheet["cache_control"] == "no-cache", task003_run_sheet
        assert task003_run_sheet["sha256"] == EXPECTED_ASSETS["task003-run-v2"][1], (
            task003_run_sheet
        )
        report["task003_run_sheet"] = task003_run_sheet

        # Act: wait for both the authoritative attack projection and settled
        # damage, avoiding the animation-before-hit race found in earlier gates.
        report["task003_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK003_NAME)
            + "&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task003-attack-v2") + "?")
            + ")",
        )

        # Assert: the real damaged 赵虎 consumer resolves the exact promoted
        # Task003 V2 atlas through the mutable no-cache sheet endpoint.
        assert (
            0
            < report["task003_attack_consumer"]["source_hp"]
            < report["task003_attack_consumer"]["hp_max"]
        ), report["task003_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["task003_attack_consumer"]["render_intent"]["requested_url"]
        )
        task003_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task003_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task003_attack_sheet["status"] == 200, task003_attack_sheet
        assert task003_attack_sheet["content_type"] == "image/png", task003_attack_sheet
        assert task003_attack_sheet["cache_control"] == "no-cache", task003_attack_sheet
        assert (
            task003_attack_sheet["sha256"] == EXPECTED_ASSETS["task003-attack-v2"][1]
        ), task003_attack_sheet
        report["task003_attack_sheet"] = task003_attack_sheet

        # Act: replace Task003 through the ordinary server-owned pet-combat
        # route with canonical 盖喜 while the starter pet remains equipped.
        # No client action or sprite URL is forced.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + TASK004_TEMPLATE)
            + ");true"
        )

        # Assert: the ordinary server-owned pursuit reaches the promoted
        # Task004 running sheet before the same actor enters attack.
        report["task004_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK004_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task004-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["task004_run_consumer"]["render_intent"]["requested_url"]
        )
        task004_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task004_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task004_run_sheet["status"] == 200, task004_run_sheet
        assert task004_run_sheet["content_type"] == "image/png", task004_run_sheet
        assert task004_run_sheet["cache_control"] == "no-cache", task004_run_sheet
        assert task004_run_sheet["sha256"] == EXPECTED_ASSETS["task004-run-v2"][1], (
            task004_run_sheet
        )
        report["task004_run_sheet"] = task004_run_sheet

        # Assert: the real damaged 盖喜 consumer naturally reaches attack and
        # resolves the exact promoted 88-frame Task004 atlas.
        report["task004_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK004_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task004-attack-v2") + "?")
            + ")",
        )
        assert (
            0
            < report["task004_attack_consumer"]["source_hp"]
            < report["task004_attack_consumer"]["hp_max"]
        ), report["task004_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["task004_attack_consumer"]["render_intent"]["requested_url"]
        )
        task004_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task004_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task004_attack_sheet["status"] == 200, task004_attack_sheet
        assert task004_attack_sheet["content_type"] == "image/png", task004_attack_sheet
        assert task004_attack_sheet["cache_control"] == "no-cache", task004_attack_sheet
        assert (
            task004_attack_sheet["sha256"] == EXPECTED_ASSETS["task004-attack-v2"][1]
        ), task004_attack_sheet
        report["task004_attack_sheet"] = task004_attack_sheet

        # Act: replace Task004 through the ordinary server-owned pet-combat
        # route with canonical 刑无量 while the starter pet remains equipped.
        # No client action or sprite URL is forced.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + TASK005_TEMPLATE)
            + ");true"
        )

        # Assert: the ordinary server-owned pursuit reaches the promoted
        # Task005 running sheet before the same actor enters attack.
        report["task005_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK005_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task005-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["task005_run_consumer"]["render_intent"]["requested_url"]
        )
        task005_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task005_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task005_run_sheet["status"] == 200, task005_run_sheet
        assert task005_run_sheet["content_type"] == "image/png", task005_run_sheet
        assert task005_run_sheet["cache_control"] == "no-cache", task005_run_sheet
        assert task005_run_sheet["sha256"] == EXPECTED_ASSETS["task005-run-v2"][1], (
            task005_run_sheet
        )
        report["task005_run_sheet"] = task005_run_sheet

        # Assert: the real damaged 刑无量 consumer naturally reaches attack
        # and resolves the exact promoted Task005 atlas.
        report["task005_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK005_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task005-attack-v2") + "?")
            + ")",
        )
        assert (
            0
            < report["task005_attack_consumer"]["source_hp"]
            < report["task005_attack_consumer"]["hp_max"]
        ), report["task005_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["task005_attack_consumer"]["render_intent"]["requested_url"]
        )
        task005_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task005_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task005_attack_sheet["status"] == 200, task005_attack_sheet
        assert task005_attack_sheet["content_type"] == "image/png", task005_attack_sheet
        assert task005_attack_sheet["cache_control"] == "no-cache", task005_attack_sheet
        assert (
            task005_attack_sheet["sha256"] == EXPECTED_ASSETS["task005-attack-v2"][1]
        ), task005_attack_sheet
        report["task005_attack_sheet"] = task005_attack_sheet

        # Act: replace Task005 through the ordinary server-owned pet-combat
        # route with canonical 强盗无踪 while the starter pet remains equipped.
        # No client action or sprite URL is forced.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + TASK006_TEMPLATE)
            + ");true"
        )

        # Assert: the ordinary server-owned pursuit reaches the promoted
        # Task006 running sheet before the same actor enters attack.
        report["task006_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK006_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task006-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["task006_run_consumer"]["render_intent"]["requested_url"]
        )
        task006_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task006_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task006_run_sheet["status"] == 200, task006_run_sheet
        assert task006_run_sheet["content_type"] == "image/png", task006_run_sheet
        assert task006_run_sheet["cache_control"] == "no-cache", task006_run_sheet
        assert task006_run_sheet["sha256"] == EXPECTED_ASSETS["task006-run-v2"][1], (
            task006_run_sheet
        )
        report["task006_run_sheet"] = task006_run_sheet

        # Assert: the real damaged 强盗无踪 consumer naturally reaches attack
        # and resolves the exact promoted Task006 atlas.
        report["task006_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK006_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task006-attack-v2") + "?")
            + ")",
        )
        assert (
            0
            < report["task006_attack_consumer"]["source_hp"]
            < report["task006_attack_consumer"]["hp_max"]
        ), report["task006_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["task006_attack_consumer"]["render_intent"]["requested_url"]
        )
        task006_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task006_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task006_attack_sheet["status"] == 200, task006_attack_sheet
        assert task006_attack_sheet["content_type"] == "image/png", task006_attack_sheet
        assert task006_attack_sheet["cache_control"] == "no-cache", task006_attack_sheet
        assert (
            task006_attack_sheet["sha256"] == EXPECTED_ASSETS["task006-attack-v2"][1]
        ), task006_attack_sheet
        report["task006_attack_sheet"] = task006_attack_sheet

        # Act: replace Task006 through the ordinary server-owned pet-combat
        # route with canonical 王二麻子. No client action or sprite URL is forced.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + TASK007_TEMPLATE)
            + ");true"
        )

        # Assert: the ordinary server-owned pursuit reaches the promoted
        # Task007 running sheet before the same actor enters attack.
        report["task007_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK007_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task007-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["task007_run_consumer"]["render_intent"]["requested_url"]
        )
        task007_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task007_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task007_run_sheet["status"] == 200, task007_run_sheet
        assert task007_run_sheet["content_type"] == "image/png", task007_run_sheet
        assert task007_run_sheet["cache_control"] == "no-cache", task007_run_sheet
        assert task007_run_sheet["sha256"] == EXPECTED_ASSETS["task007-run-v2"][1], (
            task007_run_sheet
        )
        report["task007_run_sheet"] = task007_run_sheet

        # Assert: one real consumer of the shared Task007 source naturally
        # reaches attack and resolves the promoted atlas.
        report["task007_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(TASK007_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task007-attack-v2") + "?")
            + ")",
        )
        assert (
            0
            < report["task007_attack_consumer"]["source_hp"]
            < report["task007_attack_consumer"]["hp_max"]
        ), report["task007_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["task007_attack_consumer"]["render_intent"]["requested_url"]
        )
        task007_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task007_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task007_attack_sheet["status"] == 200, task007_attack_sheet
        assert task007_attack_sheet["content_type"] == "image/png", task007_attack_sheet
        assert task007_attack_sheet["cache_control"] == "no-cache", task007_attack_sheet
        assert (
            task007_attack_sheet["sha256"] == EXPECTED_ASSETS["task007-attack-v2"][1]
        ), task007_attack_sheet
        report["task007_attack_sheet"] = task007_attack_sheet

        # Act: replace Task007 with the canonical 四角鹿 consumer through the
        # ordinary server-owned pet-combat route. The client never forces the
        # action or sprite URL; the actor's normal AI must enter 攻击 itself.
        # Act: dispatch the ordinary server-owned combat fixture and begin
        # observing in the same browser task. The deer can traverse its short
        # approach between two separate Pwright commands, so capture the first
        # natural running projection without forcing an action or sprite URL.
        report["animal006_run_consumer"] = browser.ev(
            "new Promise((resolve,reject)=>{const deadline=performance.now()+45000;"
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL006_TEMPLATE)
            + ");const poll=()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");if(t?.name==="
            + json.dumps(ANIMAL006_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal006-run-v2") + "?")
            + "))return resolve(t);if(performance.now()>deadline)"
            "return reject(new Error('timed out observing Animal006 running'));"
            "requestAnimationFrame(poll);};poll();})"
        )
        assert (
            "asset-revision=3"
            in report["animal006_run_consumer"]["render_intent"]["requested_url"]
        )
        animal006_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal006_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal006_run_sheet["status"] == 200, animal006_run_sheet
        assert animal006_run_sheet["content_type"] == "image/png", animal006_run_sheet
        assert animal006_run_sheet["cache_control"] == "no-cache", animal006_run_sheet
        assert (
            animal006_run_sheet["sha256"] == EXPECTED_ASSETS["animal006-run-v2"][1]
        ), animal006_run_sheet
        report["animal006_run_sheet"] = animal006_run_sheet

        # Assert: the same authoritative actor naturally transitions from the
        # promoted running sheet into its promoted attack sheet.
        report["animal006_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL006_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal006-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal006_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal006_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal006_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal006_attack_sheet["status"] == 200, animal006_attack_sheet
        assert animal006_attack_sheet["content_type"] == "image/png", (
            animal006_attack_sheet
        )
        assert animal006_attack_sheet["cache_control"] == "no-cache", (
            animal006_attack_sheet
        )
        assert (
            animal006_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal006-attack-v2"][1]
        ), animal006_attack_sheet
        report["animal006_attack_sheet"] = animal006_attack_sheet

        # Act: replace the deer with the canonical 斑纹虎 consumer through the
        # ordinary server-owned pet-combat route. The client does not force an
        # action or sprite URL; the actor's normal AI must enter 攻击 itself.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL008_TEMPLATE)
            + ");true"
        )

        # Assert: the authoritative tiger naturally chases with the promoted
        # Animal008 running sheet before it reaches attack range. The client
        # does not force an action or sprite URL.
        report["animal008_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL008_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal008-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal008_run_consumer"]["render_intent"]["requested_url"]
        )
        animal008_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal008_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal008_run_sheet["status"] == 200, animal008_run_sheet
        assert animal008_run_sheet["content_type"] == "image/png", animal008_run_sheet
        assert animal008_run_sheet["cache_control"] == "no-cache", animal008_run_sheet
        assert (
            animal008_run_sheet["sha256"] == EXPECTED_ASSETS["animal008-run-v2"][1]
        ), animal008_run_sheet
        report["animal008_run_sheet"] = animal008_run_sheet

        # Assert: the authoritative tiger naturally selects the promoted
        # Animal008 attack atlas while alive and attacking the player or pet.
        report["animal008_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL008_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal008-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal008_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal008_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal008_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal008_attack_sheet["status"] == 200, animal008_attack_sheet
        assert animal008_attack_sheet["content_type"] == "image/png", (
            animal008_attack_sheet
        )
        assert animal008_attack_sheet["cache_control"] == "no-cache", (
            animal008_attack_sheet
        )
        assert (
            animal008_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal008-attack-v2"][1]
        ), animal008_attack_sheet
        report["animal008_attack_sheet"] = animal008_attack_sheet

        # Act: replace the tiger with the canonical 桐柏山花斑豹 consumer through
        # the ordinary server-owned pet-combat route. The client does not force
        # an action or sprite URL; the leopard's normal AI must enter 攻击.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL009_TEMPLATE)
            + ");true"
        )

        # Assert: before reaching attack range, the authoritative leopard must
        # naturally chase through the promoted Animal009 running atlas. The
        # client does not force the action or sprite URL.
        report["animal009_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL009_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal009-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal009_run_consumer"]["render_intent"]["requested_url"]
        )
        animal009_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal009_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal009_run_sheet["status"] == 200, animal009_run_sheet
        assert animal009_run_sheet["content_type"] == "image/png", animal009_run_sheet
        assert animal009_run_sheet["cache_control"] == "no-cache", animal009_run_sheet
        assert (
            animal009_run_sheet["sha256"] == EXPECTED_ASSETS["animal009-run-v2"][1]
        ), animal009_run_sheet
        report["animal009_run_sheet"] = animal009_run_sheet

        # Assert: the authoritative leopard naturally selects the promoted
        # Animal009 attack atlas while alive and attacking the player or pet.
        report["animal009_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL009_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal009-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal009_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal009_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal009_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal009_attack_sheet["status"] == 200, animal009_attack_sheet
        assert animal009_attack_sheet["content_type"] == "image/png", (
            animal009_attack_sheet
        )
        assert animal009_attack_sheet["cache_control"] == "no-cache", (
            animal009_attack_sheet
        )
        assert (
            animal009_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal009-attack-v2"][1]
        ), animal009_attack_sheet
        report["animal009_attack_sheet"] = animal009_attack_sheet

        # Act: replace the leopard with the canonical Wushan grey-bear
        # consumer through the ordinary server-owned pet-combat route.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL010_TEMPLATE)
            + ");true"
        )

        # Assert: before reaching attack range, the authoritative bear must
        # naturally chase through the promoted Animal010 running atlas. The
        # client does not force the action or sprite URL.
        report["animal010_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL010_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal010-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal010_run_consumer"]["render_intent"]["requested_url"]
        )
        animal010_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal010_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal010_run_sheet["status"] == 200, animal010_run_sheet
        assert animal010_run_sheet["content_type"] == "image/png", animal010_run_sheet
        assert animal010_run_sheet["cache_control"] == "no-cache", animal010_run_sheet
        assert (
            animal010_run_sheet["sha256"] == EXPECTED_ASSETS["animal010-run-v2"][1]
        ), animal010_run_sheet
        report["animal010_run_sheet"] = animal010_run_sheet

        # Assert: the authoritative bear naturally selects the promoted
        # Animal010 attack atlas while alive and attacking the player or pet.
        report["animal010_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL010_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal010-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal010_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal010_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal010_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal010_attack_sheet["status"] == 200, animal010_attack_sheet
        assert animal010_attack_sheet["content_type"] == "image/png", (
            animal010_attack_sheet
        )
        assert animal010_attack_sheet["cache_control"] == "no-cache", (
            animal010_attack_sheet
        )
        assert (
            animal010_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal010-attack-v2"][1]
        ), animal010_attack_sheet
        report["animal010_attack_sheet"] = animal010_attack_sheet

        # Act: replace the bear with the canonical wild-monkey consumer through
        # the ordinary server-owned pet-combat route. The client does not force
        # an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL011_TEMPLATE)
            + ");true"
        )

        # Act: observe the ordinary server-owned chase before the wild monkey
        # reaches attack range. The browser does not force an action or URL.
        report["animal011_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL011_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal011-run-v2") + "?")
            + ")",
        )

        # Assert: the live moving source consumer resolves the exact promoted
        # Animal011 running atlas through the mutable no-cache endpoint.
        assert (
            "asset-revision=3"
            in report["animal011_run_consumer"]["render_intent"]["requested_url"]
        )
        animal011_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal011_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal011_run_sheet["status"] == 200, animal011_run_sheet
        assert animal011_run_sheet["content_type"] == "image/png", animal011_run_sheet
        assert animal011_run_sheet["cache_control"] == "no-cache", animal011_run_sheet
        assert (
            animal011_run_sheet["sha256"] == EXPECTED_ASSETS["animal011-run-v2"][1]
        ), animal011_run_sheet
        report["animal011_run_sheet"] = animal011_run_sheet

        # Assert: the living authoritative monkey naturally reaches attack and
        # resolves the promoted Animal011 attack atlas.
        report["animal011_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL011_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal011-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal011_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal011_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal011_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal011_attack_sheet["status"] == 200, animal011_attack_sheet
        assert animal011_attack_sheet["content_type"] == "image/png", (
            animal011_attack_sheet
        )
        assert animal011_attack_sheet["cache_control"] == "no-cache", (
            animal011_attack_sheet
        )
        assert (
            animal011_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal011-attack-v2"][1]
        ), animal011_attack_sheet
        report["animal011_attack_sheet"] = animal011_attack_sheet

        # Act: replace the monkey with the canonical green-crocodile consumer
        # through the ordinary server-owned pet-combat route. The client does
        # not force an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL012_TEMPLATE)
            + ");true"
        )

        # Act: observe the ordinary server-owned chase before the crocodile
        # reaches attack range. The browser does not force an action or URL.
        report["animal012_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL012_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal012-run-v2") + "?")
            + ")",
        )

        # Assert: the live moving source consumer resolves the exact promoted
        # Animal012 running atlas through the mutable no-cache endpoint.
        assert (
            "asset-revision=3"
            in report["animal012_run_consumer"]["render_intent"]["requested_url"]
        )
        animal012_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal012_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal012_run_sheet["status"] == 200, animal012_run_sheet
        assert animal012_run_sheet["content_type"] == "image/png", animal012_run_sheet
        assert animal012_run_sheet["cache_control"] == "no-cache", animal012_run_sheet
        assert (
            animal012_run_sheet["sha256"] == EXPECTED_ASSETS["animal012-run-v2"][1]
        ), animal012_run_sheet
        report["animal012_run_sheet"] = animal012_run_sheet

        # Assert: the living authoritative crocodile naturally reaches its
        # attack action and resolves the promoted Animal012 attack atlas.
        report["animal012_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL012_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal012-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal012_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal012_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal012_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal012_attack_sheet["status"] == 200, animal012_attack_sheet
        assert animal012_attack_sheet["content_type"] == "image/png", (
            animal012_attack_sheet
        )
        assert animal012_attack_sheet["cache_control"] == "no-cache", (
            animal012_attack_sheet
        )
        assert (
            animal012_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal012-attack-v2"][1]
        ), animal012_attack_sheet
        report["animal012_attack_sheet"] = animal012_attack_sheet

        # Act: replace the crocodile with the canonical hippo consumer through
        # the ordinary server-owned pet-combat route while the equipped starter
        # pet is still present. The client does not force an action or URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL013_TEMPLATE)
            + ");true"
        )

        # Assert: before reaching attack range, the authoritative hippo
        # naturally enters its running action and resolves the exact promoted
        # 8x5 atlas through the mutable no-cache endpoint.
        report["animal013_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL013_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal013-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal013_run_consumer"]["render_intent"]["requested_url"]
        )
        animal013_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal013_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal013_run_sheet["status"] == 200, animal013_run_sheet
        assert animal013_run_sheet["content_type"] == "image/png", animal013_run_sheet
        assert animal013_run_sheet["cache_control"] == "no-cache", animal013_run_sheet
        assert (
            animal013_run_sheet["sha256"] == EXPECTED_ASSETS["animal013-run-v2"][1]
        ), animal013_run_sheet
        report["animal013_run_sheet"] = animal013_run_sheet

        # Act: replace the hippo with the canonical Jiangling wild-elephant
        # consumer through the same ordinary server-owned pet-combat route.
        # The client does not force the action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL015_TEMPLATE)
            + ");true"
        )

        # Assert: before reaching attack range, the authoritative elephant
        # naturally enters its running action and resolves the exact promoted
        # 8x10 atlas through the mutable no-cache endpoint.
        report["animal015_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL015_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal015-run-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal015_run_consumer"]["render_intent"]["requested_url"]
        )
        animal015_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal015_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal015_run_sheet["status"] == 200, animal015_run_sheet
        assert animal015_run_sheet["content_type"] == "image/png", animal015_run_sheet
        assert animal015_run_sheet["cache_control"] == "no-cache", animal015_run_sheet
        assert (
            animal015_run_sheet["sha256"] == EXPECTED_ASSETS["animal015-run-v2"][1]
        ), animal015_run_sheet
        report["animal015_run_sheet"] = animal015_run_sheet

        # Assert: the living authoritative elephant naturally reaches attack
        # range and resolves the promoted 8x10 attack atlas.
        report["animal015_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL015_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal015-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal015_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal015_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal015_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal015_attack_sheet["status"] == 200, animal015_attack_sheet
        assert animal015_attack_sheet["content_type"] == "image/png", (
            animal015_attack_sheet
        )
        assert animal015_attack_sheet["cache_control"] == "no-cache", (
            animal015_attack_sheet
        )
        assert (
            animal015_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal015-attack-v2"][1]
        ), animal015_attack_sheet
        report["animal015_attack_sheet"] = animal015_attack_sheet

        # Act: replace the elephant with the canonical Huayu Cave blue-spider
        # consumer through the ordinary server-owned pet-combat route. The
        # client does not force an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL016_TEMPLATE)
            + ");true"
        )

        # Act: the source spider has speed 1 and the reusable combat fixture
        # starts outside its 300-unit magic range. Use one real ground click to
        # move the player close enough for the ordinary server AI to finish its
        # approach before the fixture's protection timer expires.
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL016_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal016-run-v2-with-original-directions")
                + "?"
            )
            + ");})()"
        )
        report["animal016_run_before_approach"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal016_run_before_approach"]["render_intent"]["requested_url"]
        )
        animal016_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal016_run_before_approach"]["render_intent"][
                    "requested_url"
                ]
            ),
        )
        assert animal016_run_sheet["status"] == 200, animal016_run_sheet
        assert animal016_run_sheet["content_type"] == "image/png", animal016_run_sheet
        assert animal016_run_sheet["cache_control"] == "no-cache", animal016_run_sheet
        assert (
            animal016_run_sheet["sha256"]
            == EXPECTED_ASSETS["animal016-run-v2-with-original-directions"][1]
        ), animal016_run_sheet
        report["animal016_run_sheet"] = animal016_run_sheet
        animal016_ground = click_clear_ground(browser)
        report["animal016_approach_click"] = animal016_ground["viewport"]
        report["animal016_approach_ground"] = animal016_ground

        # Assert: the living authoritative spider naturally reaches attack
        # range and resolves the promoted 8x10 attack atlas.
        report["animal016_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL016_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal016-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal016_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal016_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal016_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal016_attack_sheet["status"] == 200, animal016_attack_sheet
        assert animal016_attack_sheet["content_type"] == "image/png", (
            animal016_attack_sheet
        )
        assert animal016_attack_sheet["cache_control"] == "no-cache", (
            animal016_attack_sheet
        )
        assert (
            animal016_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal016-attack-v2"][1]
        ), animal016_attack_sheet
        report["animal016_attack_sheet"] = animal016_attack_sheet

        # Act/Assert: start the canonical multi-eyed-spider combat preview and
        # observe its natural Run in the same browser eval. Its short source
        # approach can finish before a separate wait or ground-click round trip;
        # a fresh navigation request is not evidence that the player moved.
        # Action, direction, frame and URL remain server-owned.
        report["animal017_run_before_approach"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL017_NAME)
            + "&&t.chr_file==='/char/地图/华东/花雨洞/多目狼蛛.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal017-run-v2") + "?")
            + ")",
            initial_command="previewpetcombat " + ANIMAL017_TEMPLATE,
        )
        assert (
            "asset-revision=3"
            in report["animal017_run_before_approach"]["render_intent"]["requested_url"]
        )
        animal017_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal017_run_before_approach"]["render_intent"][
                    "requested_url"
                ]
            ),
        )
        assert animal017_run_sheet["status"] == 200, animal017_run_sheet
        assert animal017_run_sheet["content_type"] == "image/png", animal017_run_sheet
        assert animal017_run_sheet["cache_control"] == "no-cache", animal017_run_sheet
        assert (
            animal017_run_sheet["sha256"] == EXPECTED_ASSETS["animal017-run-v2"][1]
        ), animal017_run_sheet
        report["animal017_run_sheet"] = animal017_run_sheet
        # Act: point toward the currently observed monster. This exercises
        # ordinary clear-ground input, but does not claim that a navigation
        # request necessarily moves the player across source obstacles.
        # Re-read the target after Run because it can move during atlas fetch.
        wait_for_ground_origin(browser)
        animal017_settled_target = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert animal017_settled_target["name"] == ANIMAL017_NAME
        assert animal017_settled_target["source_hp"] > 0
        animal017_approach_preferred = approach_ground_preferred(
            animal017_settled_target
        )
        report["animal017_settled_target"] = animal017_settled_target
        animal017_ground = click_clear_ground(
            browser, preferred=animal017_approach_preferred
        )
        report["animal017_approach_preferred"] = animal017_approach_preferred
        report["animal017_approach_click"] = animal017_ground["viewport"]
        report["animal017_approach_ground"] = animal017_ground

        # Assert: the living authoritative spider naturally reaches attack
        # range and resolves the newly promoted 8x10 attack atlas.
        report["animal017_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL017_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal017-attack-v2") + "?")
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal017_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal017_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal017_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal017_attack_sheet["status"] == 200, animal017_attack_sheet
        assert animal017_attack_sheet["content_type"] == "image/png", (
            animal017_attack_sheet
        )
        assert animal017_attack_sheet["cache_control"] == "no-cache", (
            animal017_attack_sheet
        )
        assert (
            animal017_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal017-attack-v2"][1]
        ), animal017_attack_sheet
        report["animal017_attack_sheet"] = animal017_attack_sheet

        # Act: replace the multi-eyed spider with the canonical Tiantai
        # poison-bee-king consumer through the ordinary server-owned combat
        # preview. The client does not force an action, direction, frame,
        # position, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL018_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL018_NAME)
            + "&&t.chr_file==='/char/地图/华东/天台山/毒蜂王.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0;})()"
        )

        # Assert: before changing player position, the authoritative poison bee
        # king naturally chases through its mixed V2/original 8x11 running
        # atlas. The client does not force an action, direction, frame, or URL.
        report["animal018_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL018_NAME)
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal018-run-v2-with-original-direction")
                + "?"
            )
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal018_run_consumer"]["render_intent"]["requested_url"]
        )
        animal018_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal018_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal018_run_sheet["status"] == 200, animal018_run_sheet
        assert animal018_run_sheet["content_type"] == "image/png", animal018_run_sheet
        assert animal018_run_sheet["cache_control"] == "no-cache", animal018_run_sheet
        assert (
            animal018_run_sheet["sha256"]
            == EXPECTED_ASSETS["animal018-run-v2-with-original-direction"][1]
        ), animal018_run_sheet
        report["animal018_run_sheet"] = animal018_run_sheet

        animal018_ground = click_clear_ground(browser)
        report["animal018_approach_click"] = animal018_ground["viewport"]
        report["animal018_approach_ground"] = animal018_ground

        # Assert: the authoritative poison bee king naturally reaches attack
        # range and resolves the mixed V2/original 8x10 attack atlas.
        report["animal018_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL018_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal018-attack-v2-with-original-direction")
                + "?"
            )
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal018_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal018_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal018_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal018_attack_sheet["status"] == 200, animal018_attack_sheet
        assert animal018_attack_sheet["content_type"] == "image/png", (
            animal018_attack_sheet
        )
        assert animal018_attack_sheet["cache_control"] == "no-cache", (
            animal018_attack_sheet
        )
        assert (
            animal018_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal018-attack-v2-with-original-direction"][1]
        ), animal018_attack_sheet
        report["animal018_attack_sheet"] = animal018_attack_sheet

        # Arrange: detach the starter pet before replacing the combat preview.
        # The previous pet-combat step can already have a hit in flight; merely
        # clearing its target is not enough to protect a later one-HP fixture.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal018_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }

        # Arrange: replace the combat-preview poison bee king with the same
        # canonical consumer at one HP while the pet is detached.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL018_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL018_NAME)
            + "&&t.chr_file==='/char/地图/华东/天台山/毒蜂王.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal018-stand-v2") + "?")
            + ");})()"
        )
        report["animal018_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal018_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal018_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal018_stand_sheet["status"] == 200, animal018_stand_sheet
        assert animal018_stand_sheet["content_type"] == "image/png", (
            animal018_stand_sheet
        )
        assert animal018_stand_sheet["cache_control"] == "no-cache", (
            animal018_stand_sheet
        )
        assert (
            animal018_stand_sheet["sha256"] == EXPECTED_ASSETS["animal018-stand-v2"][1]
        ), animal018_stand_sheet
        report["animal018_stand_sheet"] = animal018_stand_sheet
        animal018_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )

        # Act: one ordinary authoritative basic attack kills the source-backed
        # consumer; the client does not force action, direction, frame, or URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal018_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert: the server naturally projects the complete 8x10 V2 death
        # atlas and both actor/static routes serve the installed bytes.
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL018_NAME)
            + "&&t.source_hp===0&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal018-death-v2") + "?")
            + ");})()"
        )
        report["animal018_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal018_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal018_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal018_death_sheet["status"] == 200, animal018_death_sheet
        assert animal018_death_sheet["content_type"] == "image/png", (
            animal018_death_sheet
        )
        assert animal018_death_sheet["cache_control"] == "no-cache", (
            animal018_death_sheet
        )
        assert (
            animal018_death_sheet["sha256"] == EXPECTED_ASSETS["animal018-death-v2"][1]
        ), animal018_death_sheet
        report["animal018_death_sheet"] = animal018_death_sheet

        # Restore the exact starter pet before later ordinary pet-combat
        # projections. This proves the isolation step is reversible through
        # the player-visible inventory UI.
        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal018_death"] = True

        # Arrange: replace the poison-bee-king fixture with the canonical
        # source-backed wild goat through the ordinary server combat preview.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL019_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL019_NAME)
            + "&&t.chr_file==='/char/任务/野山羊.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0;})()"
        )

        # Assert: before changing player position, the authoritative wild goat
        # naturally chases through its complete V2 8x10 running atlas. The
        # client does not force an action, direction, frame, position, or URL.
        report["animal019_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL019_NAME)
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal019-run-v2") + "?")
            + ")",
        )
        animal019_run_url = report["animal019_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal019_run_url
        assert "fw=320&fh=240&cols=10&rows=8" in animal019_run_url
        animal019_run_sheet = fetch_hash(browser, actor_sheet_url(animal019_run_url))
        assert animal019_run_sheet["status"] == 200, animal019_run_sheet
        assert animal019_run_sheet["content_type"] == "image/png", animal019_run_sheet
        assert animal019_run_sheet["cache_control"] == "no-cache", animal019_run_sheet
        assert (
            animal019_run_sheet["sha256"] == EXPECTED_ASSETS["animal019-run-v2"][1]
        ), animal019_run_sheet
        report["animal019_run_sheet"] = animal019_run_sheet
        # The original Hangzhou obstacle map has a wall between this goat's
        # first +384 X spawn and the equipped pet. Its source route can detour
        # outward through the strict 400 X target-loss boundary before an
        # attack is due. Preserve the first natural Run above, then move the
        # player to a source-passable straight corridor and engage a fresh
        # ordinary pet-combat preview there, as in the fox case below.
        wait_for_ground_origin(browser)
        animal019_before_approach = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player,map:r.map,entities:r.entities};})()"
        )
        animal019_lane = source_open_fox_lane(
            animal019_before_approach["player"],
            animal019_before_approach["entities"],
            animal019_before_approach["map"]["name"],
        )
        animal019_ground = click_clear_ground(
            browser, preferred=tuple(animal019_lane["logical"])
        )
        assert animal019_ground["logical"] == animal019_lane["logical"], (
            animal019_lane,
            animal019_ground,
        )
        assert animal019_ground["fresh_navigation"] and animal019_ground[
            "witnessed_click"
        ], animal019_ground
        assert (
            sum(
                (actual - expected) ** 2
                for actual, expected in zip(
                    animal019_ground["actual_navigation"],
                    animal019_lane["destination"],
                    strict=True,
                )
            )
            <= 32**2
        ), animal019_ground
        report["animal019_approach_click"] = animal019_ground["viewport"]
        report["animal019_approach_ground"] = animal019_ground
        report["animal019_source_open_lane"] = animal019_lane

        # A fresh navigation request is not arrival: the server-confirmed
        # position must actually move into the checked lane and settle first.
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "const o=" + json.dumps(animal019_lane["origin"]) + ";"
            "const d=" + json.dumps(animal019_lane["destination"]) + ";"
            "const moved=(p.confirmed[0]-o[0])**2+(p.confirmed[1]-o[1])**2;"
            "const remaining=(p.confirmed[0]-d[0])**2+(p.confirmed[1]-d[1])**2;"
            "return moved>=32**2&&remaining<=32**2&&p.moving===false"
            "&&p.path_waiting===false&&p.route_destination===null;})()"
        )
        animal019_arrival = browser.ev("JSON.parse(window.xlqy_render()).player")
        assert (
            sum(
                (actual - origin) ** 2
                for actual, origin in zip(
                    animal019_arrival["confirmed"],
                    animal019_lane["origin"],
                    strict=True,
                )
            )
            >= 32**2
        ), animal019_arrival
        report["animal019_confirmed_arrival"] = animal019_arrival

        # Arm the observer in the same browser evaluation that starts the
        # fresh preview. The new spawn must be near the checked lane, so the
        # prior goat's same-name Run cannot satisfy this second natural chase.
        animal019_destination = animal019_lane["destination"]
        report["animal019_reengaged_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL019_NAME)
            + "&&t.chr_file==='/char/任务/野山羊.chr'"
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&Math.abs(t.world_x-"
            + str(animal019_destination[0] + 384)
            + ")<=64&&Math.abs(t.world_y-"
            + str(animal019_destination[1])
            + ")<=32"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal019-run-v2") + "?")
            + ")",
            initial_command="previewpetcombat " + ANIMAL019_TEMPLATE,
        )
        animal019_reengaged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player.confirmed,pet:r.entities.find(e=>e.actor_class==='pet'),"
            "goat:r.entities.find(e=>e.id===" + json.dumps(NPC001_TARGET_ID) + ")};})()"
        )
        assert animal019_reengaged["goat"]["name"] == ANIMAL019_NAME
        assert animal019_reengaged["player"] == animal019_arrival["confirmed"]
        assert animal019_reengaged["pet"]["source_hp"] > 0
        assert (
            abs(
                animal019_reengaged["goat"]["world_x"]
                - animal019_reengaged["pet"]["world_x"]
            )
            < 400
        ), animal019_reengaged
        assert (
            abs(
                animal019_reengaged["goat"]["world_y"]
                - animal019_reengaged["pet"]["world_y"]
            )
            < 200
        ), animal019_reengaged
        report["animal019_reengaged"] = animal019_reengaged

        # Assert: this re-engaged goat's own attack resolves the mixed six-V2/
        # two-original 8x10 atlas; no action, frame, direction, or URL is forced.
        report["animal019_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL019_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal019-attack-v2-with-original-directions")
                + "?"
            )
            + ")",
        )
        animal019_requested_url = report["animal019_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal019_requested_url
        assert "fw=320&fh=240&cols=10&rows=8" in animal019_requested_url
        animal019_attack_sheet = fetch_hash(
            browser, actor_sheet_url(animal019_requested_url)
        )
        assert animal019_attack_sheet["status"] == 200, animal019_attack_sheet
        assert animal019_attack_sheet["content_type"] == "image/png", (
            animal019_attack_sheet
        )
        assert animal019_attack_sheet["cache_control"] == "no-cache", (
            animal019_attack_sheet
        )
        assert (
            animal019_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal019-attack-v2-with-original-directions"][1]
        ), animal019_attack_sheet
        report["animal019_attack_sheet"] = animal019_attack_sheet

        # Arrange: detach the starter pet before replacing the live combat
        # goat with the same canonical consumer at one HP. This prevents an
        # already queued pet strike from stealing the lethal attribution.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal019_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL019_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL019_NAME)
            + "&&t.chr_file==='/char/任务/野山羊.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal019-stand-v2-with-original-direction")
                + "?"
            )
            + ");})()"
        )
        report["animal019_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal019_stand_url = report["animal019_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal019_stand_url
        assert "fw=320&fh=240&cols=10&rows=8" in animal019_stand_url
        animal019_stand_sheet = fetch_hash(
            browser, actor_sheet_url(animal019_stand_url)
        )
        assert animal019_stand_sheet["status"] == 200, animal019_stand_sheet
        assert animal019_stand_sheet["content_type"] == "image/png", (
            animal019_stand_sheet
        )
        assert animal019_stand_sheet["cache_control"] == "no-cache", (
            animal019_stand_sheet
        )
        assert (
            animal019_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal019-stand-v2-with-original-direction"][1]
        ), animal019_stand_sheet
        report["animal019_stand_sheet"] = animal019_stand_sheet
        animal019_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal019_death_arranged"] = animal019_death_arranged

        # Act: one normal authoritative player attack kills the one-HP source
        # consumer. The client never injects its action, direction, frame, or
        # sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal019_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert: the server naturally selects the complete 8x10 V2 death
        # atlas and the mutable actor endpoint serves the installed bytes.
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL019_NAME)
            + "&&t.source_hp===0&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal019-death-v2") + "?")
            + ");})()"
        )
        report["animal019_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal019_death_url = report["animal019_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal019_death_url
        assert "fw=320&fh=240&cols=10&rows=8" in animal019_death_url
        animal019_death_sheet = fetch_hash(
            browser, actor_sheet_url(animal019_death_url)
        )
        assert animal019_death_sheet["status"] == 200, animal019_death_sheet
        assert animal019_death_sheet["content_type"] == "image/png", (
            animal019_death_sheet
        )
        assert animal019_death_sheet["cache_control"] == "no-cache", (
            animal019_death_sheet
        )
        assert (
            animal019_death_sheet["sha256"] == EXPECTED_ASSETS["animal019-death-v2"][1]
        ), animal019_death_sheet
        report["animal019_death_sheet"] = animal019_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal019_death"] = True

        # Arrange: replace the wild-goat corpse with the canonical 七星洞
        # flying bat through the ordinary server-owned combat preview.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL021_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL021_NAME)
            + "&&t.chr_file==='/char/地图/华东/七星洞/飞天蝙蝠.chr'"
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite';})()"
        )

        # Assert: before movement or combat, the server naturally projects the
        # canonical flying bat through the mixed six-V2/two-original 8x12
        # standing atlas.  The atomic snapshot avoids racing the first AI tick.
        report["animal021_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL021_NAME)
            + "&&t.render_intent?.action==='站立'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal021-stand-v2-with-original-directions")
                + "?"
            )
            + ")",
        )
        animal021_stand_url = report["animal021_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal021_stand_url
        assert "fw=320&fh=240&cols=12&rows=8" in animal021_stand_url
        animal021_stand_sheet = fetch_hash(
            browser, actor_sheet_url(animal021_stand_url)
        )
        assert animal021_stand_sheet["status"] == 200, animal021_stand_sheet
        assert animal021_stand_sheet["content_type"] == "image/png", (
            animal021_stand_sheet
        )
        assert animal021_stand_sheet["cache_control"] == "no-cache", (
            animal021_stand_sheet
        )
        assert (
            animal021_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal021-stand-v2-with-original-directions"][1]
        ), animal021_stand_sheet
        report["animal021_stand_sheet"] = animal021_stand_sheet
        # Act: one real ground click lets the authoritative bat AI reach attack
        # range and choose its own action, direction, frame, and sprite URL.
        animal021_ground = click_clear_ground(browser)
        report["animal021_approach_click"] = animal021_ground["viewport"]
        report["animal021_approach_ground"] = animal021_ground

        # Assert: the natural attack resolves the mixed six-V2/two-original
        # 8x7 atlas through the mutable no-cache actor route.
        report["animal021_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL021_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal021-attack-v2-with-original-directions")
                + "?"
            )
            + ")",
        )
        animal021_attack_url = report["animal021_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal021_attack_url
        assert "fw=320&fh=240&cols=7&rows=8" in animal021_attack_url
        animal021_attack_sheet = fetch_hash(
            browser, actor_sheet_url(animal021_attack_url)
        )
        assert animal021_attack_sheet["status"] == 200, animal021_attack_sheet
        assert animal021_attack_sheet["content_type"] == "image/png", (
            animal021_attack_sheet
        )
        assert animal021_attack_sheet["cache_control"] == "no-cache", (
            animal021_attack_sheet
        )
        assert (
            animal021_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal021-attack-v2-with-original-directions"][1]
        ), animal021_attack_sheet
        report["animal021_attack_sheet"] = animal021_attack_sheet

        # Arrange: detach the starter pet before replacing the live bat with
        # the same canonical source consumer at one HP. This keeps the lethal
        # action attributable to the player instead of an already queued pet
        # strike.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal021_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL021_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL021_NAME)
            + "&&t.chr_file==='/char/地图/华东/七星洞/飞天蝙蝠.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        animal021_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal021_death_arranged"] = animal021_death_arranged

        # Act: one ordinary authoritative player attack kills the one-HP bat.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal021_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert: the server naturally binds the mixed six-V2/two-original
        # 8x7 death atlas and serves the installed bytes through the mutable
        # no-cache actor endpoint.
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL021_NAME)
            + "&&t.source_hp===0&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal021-death-v2-with-original-directions")
                + "?"
            )
            + ");})()"
        )
        report["animal021_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal021_death_url = report["animal021_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal021_death_url
        assert "fw=320&fh=240&cols=7&rows=8" in animal021_death_url
        animal021_death_sheet = fetch_hash(
            browser, actor_sheet_url(animal021_death_url)
        )
        assert animal021_death_sheet["status"] == 200, animal021_death_sheet
        assert animal021_death_sheet["content_type"] == "image/png", (
            animal021_death_sheet
        )
        assert animal021_death_sheet["cache_control"] == "no-cache", (
            animal021_death_sheet
        )
        assert (
            animal021_death_sheet["sha256"]
            == EXPECTED_ASSETS["animal021-death-v2-with-original-directions"][1]
        ), animal021_death_sheet
        report["animal021_death_sheet"] = animal021_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal021_death"] = True

        # Arrange: replace the bat corpse with the unique canonical task-source
        # toad consumer through the ordinary server-owned combat preview.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL022_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL022_NAME)
            + "&&t.chr_file==='/char/任务/蟾蜍妖.chr'"
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite';})()"
        )

        # Assert: before changing player position, the authoritative toad
        # naturally chases through its mixed seven-V2/one-original 8x6 running
        # atlas. The client does not force action, direction, frame, position,
        # or sprite URL.
        report["animal022_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL022_NAME)
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal022-run-v2-with-original-directions")
                + "?"
            )
            + ")",
        )
        animal022_run_url = report["animal022_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal022_run_url
        assert "fw=240&fh=180&cols=6&rows=8" in animal022_run_url
        animal022_run_sheet = fetch_hash(browser, actor_sheet_url(animal022_run_url))
        assert animal022_run_sheet["status"] == 200, animal022_run_sheet
        assert animal022_run_sheet["content_type"] == "image/png", animal022_run_sheet
        assert animal022_run_sheet["cache_control"] == "no-cache", animal022_run_sheet
        assert (
            animal022_run_sheet["sha256"]
            == EXPECTED_ASSETS["animal022-run-v2-with-original-directions"][1]
        ), animal022_run_sheet
        report["animal022_run_sheet"] = animal022_run_sheet
        # Act: a real ground click lets the authoritative toad AI enter attack
        # range and choose its natural direction and frame.
        animal022_ground = click_clear_ground(browser)
        report["animal022_approach_click"] = animal022_ground["viewport"]
        report["animal022_approach_ground"] = animal022_ground

        # Assert: the server naturally binds the complete 8x10 Animal022 V2
        # attack atlas and serves the installed bytes through the mutable route.
        report["animal022_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL022_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal022-attack-v2") + "?")
            + ")",
        )
        animal022_attack_url = report["animal022_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal022_attack_url
        assert "fw=240&fh=180&cols=10&rows=8" in animal022_attack_url
        animal022_attack_sheet = fetch_hash(
            browser, actor_sheet_url(animal022_attack_url)
        )
        assert animal022_attack_sheet["status"] == 200, animal022_attack_sheet
        assert animal022_attack_sheet["content_type"] == "image/png", (
            animal022_attack_sheet
        )
        assert animal022_attack_sheet["cache_control"] == "no-cache", (
            animal022_attack_sheet
        )
        assert (
            animal022_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal022-attack-v2"][1]
        ), animal022_attack_sheet
        report["animal022_attack_sheet"] = animal022_attack_sheet

        # Arrange: detach the starter pet so it cannot race the deterministic
        # one-HP death setup, then replace the attacker with the same canonical
        # source consumer through the ordinary reward preview.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal022_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL022_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL022_NAME)
            + "&&t.chr_file==='/char/任务/蟾蜍妖.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal022-stand-v2-with-original-directions")
                + "?"
            )
            + ");})()"
        )
        report["animal022_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal022_stand_url = report["animal022_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal022_stand_url
        assert "fw=240&fh=180&cols=10&rows=8" in animal022_stand_url
        animal022_stand_sheet = fetch_hash(
            browser, actor_sheet_url(animal022_stand_url)
        )
        assert animal022_stand_sheet["status"] == 200, animal022_stand_sheet
        assert animal022_stand_sheet["content_type"] == "image/png", (
            animal022_stand_sheet
        )
        assert animal022_stand_sheet["cache_control"] == "no-cache", (
            animal022_stand_sheet
        )
        assert (
            animal022_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal022-stand-v2-with-original-directions"][1]
        ), animal022_stand_sheet
        report["animal022_stand_sheet"] = animal022_stand_sheet
        animal022_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal022_death_arranged"] = animal022_death_arranged

        # Act: one authoritative basic attack kills the one-HP toad. The client
        # does not force its action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal022_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert: the naturally selected death action resolves to the complete
        # 8x10 source-proven V2 atlas through the mutable no-cache actor route.
        report["animal022_death_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL022_NAME)
            + "&&t.source_hp===0&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal022-death-v2") + "?")
            + ")",
        )
        animal022_death_url = report["animal022_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal022_death_url
        assert "fw=240&fh=180&cols=10&rows=8" in animal022_death_url
        animal022_death_sheet = fetch_hash(
            browser, actor_sheet_url(animal022_death_url)
        )
        assert animal022_death_sheet["status"] == 200, animal022_death_sheet
        assert animal022_death_sheet["content_type"] == "image/png", (
            animal022_death_sheet
        )
        assert animal022_death_sheet["cache_control"] == "no-cache", (
            animal022_death_sheet
        )
        assert (
            animal022_death_sheet["sha256"] == EXPECTED_ASSETS["animal022-death-v2"][1]
        ), animal022_death_sheet
        report["animal022_death_sheet"] = animal022_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal022_death"] = True
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false"
            "&&p.path_waiting===false&&p.route_destination===null;})()"
        )

        # Arrange: replace Animal022 with an isolated one-HP Yandang Mountain
        # fox so its canonical standing projection can be verified without a
        # concurrently moving pet consuming the later chase window. No sprite
        # state is injected by the client.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL024_TEMPLATE)
            + ");true"
        )
        report["animal024_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL024_NAME)
            + "&&t.chr_file==='/char/地图/华东/雁荡山/狐狸.chr'"
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal024-stand-v2-with-original-directions")
                + "?"
            )
            + ")",
        )
        animal024_stand_url = report["animal024_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal024_stand_url
        assert "fw=240&fh=180&cols=9&rows=8" in animal024_stand_url
        animal024_stand_sheet = fetch_hash(
            browser, actor_sheet_url(animal024_stand_url)
        )
        assert animal024_stand_sheet["status"] == 200, animal024_stand_sheet
        assert animal024_stand_sheet["content_type"] == "image/png", (
            animal024_stand_sheet
        )
        assert animal024_stand_sheet["cache_control"] == "no-cache", (
            animal024_stand_sheet
        )
        assert (
            animal024_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal024-stand-v2-with-original-directions"][1]
        ), animal024_stand_sheet
        report["animal024_stand_sheet"] = animal024_stand_sheet

        # Arrange: create a fresh ordinary pet-combat fixture only after the
        # independent standing assertion. This atomically resets the pet to
        # the player and spawns the fox beyond attack range, so the following
        # chase is required by server-owned AI rather than depending on how
        # quickly the prior standing fetch completed.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL024_TEMPLATE)
            + ");true"
        )

        # Act: let the server-owned combat AI naturally chase the moving
        # player across that separation. The client does not force the fox's
        # action, direction, frame, position, or sprite URL.
        report["animal024_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL024_NAME)
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal024-run-v2-with-original-directions")
                + "?"
            )
            + ")",
        )
        animal024_run_url = report["animal024_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal024_run_url
        assert "fw=240&fh=180&cols=9&rows=8" in animal024_run_url
        animal024_run_sheet = fetch_hash(browser, actor_sheet_url(animal024_run_url))
        assert animal024_run_sheet["status"] == 200, animal024_run_sheet
        assert animal024_run_sheet["content_type"] == "image/png", animal024_run_sheet
        assert animal024_run_sheet["cache_control"] == "no-cache", animal024_run_sheet
        assert (
            animal024_run_sheet["sha256"]
            == EXPECTED_ASSETS["animal024-run-v2-with-original-directions"][1]
        ), animal024_run_sheet
        report["animal024_run_sheet"] = animal024_run_sheet

        # The source Hangzhou wall can route this first fox away from the pet
        # until their X separation reaches the original strict 400-unit target
        # loss boundary. Move the *player* through a real ground click to a
        # nearby source-passable straight corridor, then create a fresh ordinary
        # pet-combat fixture there. Keep the first natural Run as evidence, and
        # require a second natural Run from the same fox that later attacks.
        wait_for_ground_origin(browser)
        animal024_before_approach = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player,map:r.map,entities:r.entities};})()"
        )
        animal024_lane = source_open_fox_lane(
            animal024_before_approach["player"],
            animal024_before_approach["entities"],
            animal024_before_approach["map"]["name"],
        )
        animal024_ground = click_clear_ground(
            browser, preferred=tuple(animal024_lane["logical"])
        )
        assert animal024_ground["logical"] == animal024_lane["logical"], (
            animal024_lane,
            animal024_ground,
        )
        assert (
            animal024_ground["fresh_navigation"] and animal024_ground["witnessed_click"]
        )
        assert (
            sum(
                (actual - expected) ** 2
                for actual, expected in zip(
                    animal024_ground["actual_navigation"],
                    animal024_lane["destination"],
                    strict=True,
                )
            )
            <= 32**2
        ), animal024_ground
        report["animal024_approach_ground"] = animal024_ground
        report["animal024_source_open_lane"] = animal024_lane

        # A fresh navigation request alone is not movement. Wait for the
        # authoritative position to change and settle at the passable cell.
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "const o=" + json.dumps(animal024_lane["origin"]) + ";"
            "const d=" + json.dumps(animal024_lane["destination"]) + ";"
            "const moved=(p.confirmed[0]-o[0])**2+(p.confirmed[1]-o[1])**2;"
            "const remaining=(p.confirmed[0]-d[0])**2+(p.confirmed[1]-d[1])**2;"
            "return moved>=32**2&&remaining<=32**2&&p.moving===false"
            "&&p.path_waiting===false&&p.route_destination===null;})()"
        )
        animal024_arrival = browser.ev("JSON.parse(window.xlqy_render()).player")
        assert (
            sum(
                (actual - origin) ** 2
                for actual, origin in zip(
                    animal024_arrival["confirmed"],
                    animal024_lane["origin"],
                    strict=True,
                )
            )
            >= 32**2
        ), animal024_arrival
        report["animal024_confirmed_arrival"] = animal024_arrival

        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL024_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());"
            "const t=r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");const pet=r.entities.find(e=>e.actor_class==='pet');"
            "const d=" + json.dumps(animal024_lane["destination"]) + ";"
            "return t?.name==="
            + json.dumps(ANIMAL024_NAME)
            + "&&t.source_hp>0&&pet?.source_hp>0"
            "&&Math.abs(t.world_x-d[0]-384)<=64"
            "&&Math.abs(t.world_y-d[1])<=32"
            "&&Math.abs(t.world_x-pet.world_x)<400"
            "&&Math.abs(t.world_y-pet.world_y)<200;})()"
        )
        animal024_reengaged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "player:r.player.confirmed,pet:r.entities.find(e=>e.actor_class==='pet'),"
            "fox:r.entities.find(e=>e.id===" + json.dumps(NPC001_TARGET_ID) + ")};})()"
        )
        assert (
            abs(
                animal024_reengaged["fox"]["world_x"]
                - animal024_reengaged["pet"]["world_x"]
            )
            < 400
        ), animal024_reengaged
        assert (
            abs(
                animal024_reengaged["fox"]["world_y"]
                - animal024_reengaged["pet"]["world_y"]
            )
            < 200
        ), animal024_reengaged
        report["animal024_reengaged"] = animal024_reengaged
        report["animal024_reengaged_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL024_NAME)
            + "&&t.render_intent?.action==='跑步'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal024-run-v2-with-original-directions")
                + "?"
            )
            + ")",
        )

        # Act/Assert: the re-engaged, naturally running fox now closes range
        # without a wall detour. Its own attack binds the source-proven 8x11 V2
        # atlas; no action, direction, frame, or sprite URL is injected.
        report["animal024_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL024_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal024-attack-v2") + "?")
            + ")",
        )
        animal024_attack_url = report["animal024_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal024_attack_url
        assert "fw=240&fh=180&cols=11&rows=8" in animal024_attack_url
        animal024_attack_sheet = fetch_hash(
            browser, actor_sheet_url(animal024_attack_url)
        )
        assert animal024_attack_sheet["status"] == 200, animal024_attack_sheet
        assert animal024_attack_sheet["content_type"] == "image/png", (
            animal024_attack_sheet
        )
        assert animal024_attack_sheet["cache_control"] == "no-cache", (
            animal024_attack_sheet
        )
        assert (
            animal024_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal024-attack-v2"][1]
        ), animal024_attack_sheet
        report["animal024_attack_sheet"] = animal024_attack_sheet

        # Arrange: detach the starter pet so it cannot race the deterministic
        # one-HP death setup, then replace the attacker with the same canonical
        # fox consumer through the ordinary reward preview.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal024_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL024_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL024_NAME)
            + "&&t.chr_file==='/char/地图/华东/雁荡山/狐狸.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        animal024_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal024_death_arranged"] = animal024_death_arranged

        # Act: one authoritative basic attack kills the one-HP fox. The client
        # does not force its action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal024_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert: natural death resolves to the complete source-proven 8x9 V2
        # atlas through the mutable no-cache actor route.
        report["animal024_death_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL024_NAME)
            + "&&t.source_hp===0&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal024-death-v2") + "?")
            + ")",
        )
        animal024_death_url = report["animal024_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal024_death_url
        assert "fw=240&fh=180&cols=9&rows=8" in animal024_death_url
        animal024_death_sheet = fetch_hash(
            browser, actor_sheet_url(animal024_death_url)
        )
        assert animal024_death_sheet["status"] == 200, animal024_death_sheet
        assert animal024_death_sheet["content_type"] == "image/png", (
            animal024_death_sheet
        )
        assert animal024_death_sheet["cache_control"] == "no-cache", (
            animal024_death_sheet
        )
        assert (
            animal024_death_sheet["sha256"] == EXPECTED_ASSETS["animal024-death-v2"][1]
        ), animal024_death_sheet
        report["animal024_death_sheet"] = animal024_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal024_death"] = True

        # Arrange: replace the fox with the canonical Yandang Mountain wolf
        # through the ordinary server-owned combat preview. The client does
        # not inject sprite state.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL025_TEMPLATE)
            + ");true"
        )
        # Assert: before entering attack range, the ordinary server-owned AI
        # naturally projects the complete source-proven 8x8 running atlas.
        report["animal025_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL025_NAME)
            + "&&t.chr_file==='/char/地图/华东/雁荡山/土狼.chr'"
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal025-run-v2") + "?")
            + ")",
        )
        # Arm a bounded browser-side trace before the separate hash fetch and
        # real click commands. An 80 ms attack can otherwise finish between
        # Pwright processes without ever reaching the Python report.
        animal025_trace_token = uuid.uuid4().hex
        report["animal025_attack_trace_armed"] = browser.ev(
            arm_animal025_attack_trace_js(animal025_trace_token)
        )
        animal025_run_url = report["animal025_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal025_run_url
        assert "fw=240&fh=180&cols=8&rows=8" in animal025_run_url
        animal025_run_sheet = fetch_hash(browser, actor_sheet_url(animal025_run_url))
        assert animal025_run_sheet["status"] == 200, animal025_run_sheet
        assert animal025_run_sheet["content_type"] == "image/png", animal025_run_sheet
        assert animal025_run_sheet["cache_control"] == "no-cache", animal025_run_sheet
        assert (
            animal025_run_sheet["sha256"] == EXPECTED_ASSETS["animal025-run-v2"][1]
        ), animal025_run_sheet
        report["animal025_run_sheet"] = animal025_run_sheet

        # Act: a real ground click lets the authoritative wolf AI enter attack
        # range and select its natural direction and frame.
        animal025_ground = click_clear_ground(browser)
        report["animal025_approach_click"] = animal025_ground["viewport"]
        report["animal025_approach_ground"] = animal025_ground
        report["animal025_ground_click_marker"] = browser.ev(
            mark_animal025_ground_click_js(animal025_trace_token)
        )

        # Assert: the natural attack resolves to the mixed seven-V2/one-
        # canonical-original atlas through the mutable no-cache route.
        try:
            browser.pw(
                "wait-until",
                "window.__xlqy_animal025_attack_trace?.token==="
                + json.dumps(animal025_trace_token)
                + "&&window.__xlqy_animal025_attack_trace.done===true",
                "--timeout",
                "50000",
            )
        finally:
            # Preserve every sampled action/position/HP tick even when the
            # wait command fails. The strict attack assertion remains below.
            report["animal025_attack_trace"] = browser.ev(
                read_animal025_attack_trace_js(animal025_trace_token)
            )
        animal025_trace = report["animal025_attack_trace"]
        assert animal025_trace["reason"] == "matched", (
            "animal025 natural attack not observed; "
            f"reason={animal025_trace['reason']}, "
            f"ticks={len(animal025_trace['samples'])}, "
            f"observed_any_attack={animal025_trace['observed_any_attack']}, "
            f"last_tick={animal025_trace['samples'][-1] if animal025_trace['samples'] else None}"
        )
        report["animal025_attack_consumer"] = animal025_trace["matched_target"]
        animal025_attack_url = report["animal025_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal025_attack_url
        assert "fw=240&fh=180&cols=10&rows=8" in animal025_attack_url
        animal025_attack_sheet = fetch_hash(
            browser, actor_sheet_url(animal025_attack_url)
        )
        assert animal025_attack_sheet["status"] == 200, animal025_attack_sheet
        assert animal025_attack_sheet["content_type"] == "image/png", (
            animal025_attack_sheet
        )
        assert animal025_attack_sheet["cache_control"] == "no-cache", (
            animal025_attack_sheet
        )
        assert (
            animal025_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal025-attack-v2-with-original-direction"][1]
        ), animal025_attack_sheet
        report["animal025_attack_sheet"] = animal025_attack_sheet

        # Arrange: detach the starter pet so an already queued pet strike
        # cannot race the deterministic one-HP death fixture. Replace the
        # live wolf with the same canonical consumer through the ordinary
        # server-owned reward preview; the client never injects sprite state.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal025_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL025_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL025_NAME)
            + "&&t.chr_file==='/char/地图/华东/雁荡山/土狼.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        animal025_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal025_death_arranged"] = animal025_death_arranged

        # Assert: before the lethal action, the same real one-HP consumer is
        # naturally standing on the complete source-proven 8x8 V2 atlas. This
        # proves the promoted sheet is selected by the server-backed actor,
        # not merely available as a separately fetched static file.
        report["animal025_stand_consumer"] = animal025_death_arranged["target"]
        animal025_stand_url = report["animal025_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert report["animal025_stand_consumer"]["render_intent"]["action"] == "站立"
        assert (
            "/sprite/" + expected_sheet_id("animal025-stand-v2") + "?"
            in animal025_stand_url
        )
        assert "asset-revision=3" in animal025_stand_url
        assert "fw=240&fh=180&cols=8&rows=8" in animal025_stand_url
        animal025_stand_sheet = fetch_hash(
            browser, actor_sheet_url(animal025_stand_url)
        )
        assert animal025_stand_sheet["status"] == 200, animal025_stand_sheet
        assert animal025_stand_sheet["content_type"] == "image/png", (
            animal025_stand_sheet
        )
        assert animal025_stand_sheet["cache_control"] == "no-cache", (
            animal025_stand_sheet
        )
        assert (
            animal025_stand_sheet["sha256"] == EXPECTED_ASSETS["animal025-stand-v2"][1]
        ), animal025_stand_sheet
        report["animal025_stand_sheet"] = animal025_stand_sheet

        # Act: one authoritative basic attack kills the one-HP wolf. The
        # client does not force action, direction, frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal025_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert: the natural death projection resolves to the complete,
        # source-proven 8x10 V2 atlas through the mutable no-cache route.
        report["animal025_death_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL025_NAME)
            + "&&t.source_hp===0&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal025-death-v2") + "?")
            + ")",
        )
        animal025_death_url = report["animal025_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal025_death_url
        assert "fw=240&fh=180&cols=10&rows=8" in animal025_death_url
        animal025_death_sheet = fetch_hash(
            browser, actor_sheet_url(animal025_death_url)
        )
        assert animal025_death_sheet["status"] == 200, animal025_death_sheet
        assert animal025_death_sheet["content_type"] == "image/png", (
            animal025_death_sheet
        )
        assert animal025_death_sheet["cache_control"] == "no-cache", (
            animal025_death_sheet
        )
        assert (
            animal025_death_sheet["sha256"] == EXPECTED_ASSETS["animal025-death-v2"][1]
        ), animal025_death_sheet
        report["animal025_death_sheet"] = animal025_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal025_death"] = True

        # Arrange: replace the wolf with the canonical Wudang Mountain black
        # eagle through the ordinary server-owned combat preview. The client
        # does not inject action, direction, frame, or sprite state.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL026_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL026_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武当山/黑鹰.chr'"
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite';})()"
        )

        # Assert: before reaching attack range, the authoritative black-eagle
        # AI naturally selects the complete source-proven 8x5 running atlas.
        # This verifies the promoted sheet through its real source consumer,
        # not by forcing an action or fetching an otherwise-unused file.
        report["animal026_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL026_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武当山/黑鹰.chr'"
            + "&&t.source_hp>0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal026-run-v2") + "?")
            + ")",
        )
        animal026_run_url = report["animal026_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal026_run_url
        assert "fw=320&fh=240&cols=5&rows=8" in animal026_run_url
        animal026_run_sheet = fetch_hash(browser, actor_sheet_url(animal026_run_url))
        assert animal026_run_sheet["status"] == 200, animal026_run_sheet
        assert animal026_run_sheet["content_type"] == "image/png", animal026_run_sheet
        assert animal026_run_sheet["cache_control"] == "no-cache", animal026_run_sheet
        assert (
            animal026_run_sheet["sha256"] == EXPECTED_ASSETS["animal026-run-v2"][1]
        ), animal026_run_sheet
        report["animal026_run_sheet"] = animal026_run_sheet

        # Act: a real ground click lets the authoritative eagle AI close to
        # attack range and choose its natural direction and frame.
        animal026_ground = click_clear_ground(browser)
        report["animal026_approach_click"] = animal026_ground["viewport"]
        report["animal026_approach_ground"] = animal026_ground

        # Assert: the real source consumer selects the complete source-proven
        # 8x9 V2 attack atlas through the mutable no-cache actor route.
        report["animal026_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL026_NAME)
            + "&&t.render_intent?.action==='攻击'&&t.source_hp>0"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal026-attack-v2") + "?")
            + ")",
        )
        animal026_attack_url = report["animal026_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal026_attack_url
        assert "fw=320&fh=240&cols=9&rows=8" in animal026_attack_url
        animal026_attack_sheet = fetch_hash(
            browser, actor_sheet_url(animal026_attack_url)
        )
        assert animal026_attack_sheet["status"] == 200, animal026_attack_sheet
        assert animal026_attack_sheet["content_type"] == "image/png", (
            animal026_attack_sheet
        )
        assert animal026_attack_sheet["cache_control"] == "no-cache", (
            animal026_attack_sheet
        )
        assert (
            animal026_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal026-attack-v2"][1]
        ), animal026_attack_sheet
        report["animal026_attack_sheet"] = animal026_attack_sheet

        # Arrange: detach the starter pet so a queued companion strike cannot
        # race the deterministic one-HP black-eagle fixture. Replace the live
        # eagle through the server-owned reward preview; the client does not
        # inject sprite action, direction, frame, or URL state.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal026_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL026_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL026_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华中/武当山/黑鹰.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        animal026_death_arranged = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal026_death_arranged"] = animal026_death_arranged

        # Assert: before the lethal action, the canonical one-HP consumer
        # naturally selects the complete source-proven 8x10 standing atlas.
        report["animal026_stand_consumer"] = animal026_death_arranged["target"]
        animal026_stand_url = report["animal026_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert report["animal026_stand_consumer"]["render_intent"]["action"] == "站立"
        assert (
            "/sprite/" + expected_sheet_id("animal026-stand-v2") + "?"
            in animal026_stand_url
        )
        assert "asset-revision=3" in animal026_stand_url
        assert "fw=320&fh=240&cols=10&rows=8" in animal026_stand_url
        animal026_stand_sheet = fetch_hash(
            browser, actor_sheet_url(animal026_stand_url)
        )
        assert animal026_stand_sheet["status"] == 200, animal026_stand_sheet
        assert animal026_stand_sheet["content_type"] == "image/png", (
            animal026_stand_sheet
        )
        assert animal026_stand_sheet["cache_control"] == "no-cache", (
            animal026_stand_sheet
        )
        assert (
            animal026_stand_sheet["sha256"] == EXPECTED_ASSETS["animal026-stand-v2"][1]
        ), animal026_stand_sheet
        report["animal026_stand_sheet"] = animal026_stand_sheet

        # Act: kill the real one-HP fixture through the ordinary authoritative
        # basic-attack command.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(animal026_death_arranged["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result==='killed';})()"
        )

        # Assert: the corpse naturally selects the complete source-proven 8x9
        # death atlas through the mutable no-cache actor route.
        report["animal026_death_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL026_NAME)
            + "&&t.source_hp===0&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal026-death-v2") + "?")
            + ")",
        )
        animal026_death_url = report["animal026_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal026_death_url
        assert "fw=320&fh=240&cols=9&rows=8" in animal026_death_url
        animal026_death_sheet = fetch_hash(
            browser, actor_sheet_url(animal026_death_url)
        )
        assert animal026_death_sheet["status"] == 200, animal026_death_sheet
        assert animal026_death_sheet["content_type"] == "image/png", (
            animal026_death_sheet
        )
        assert animal026_death_sheet["cache_control"] == "no-cache", (
            animal026_death_sheet
        )
        assert (
            animal026_death_sheet["sha256"] == EXPECTED_ASSETS["animal026-death-v2"][1]
        ), animal026_death_sheet
        report["animal026_death_sheet"] = animal026_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal026_death"] = True

        # Arrange: the long cumulative matrix can leave the restored pet and
        # the next melee actor on opposite sides of source terrain. Relocate
        # through one ordinary, collision-checked ground click before creating
        # the rabbit; the server still owns the route and every combat action.
        animal005_fixture_ground = click_clear_ground(browser)
        report["animal005_fixture_click"] = animal005_fixture_ground["viewport"]
        report["animal005_fixture_ground"] = animal005_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Act: replace Task007 with the canonical Hangzhou wild-rabbit consumer
        # through the ordinary server-owned pet-combat route. The server keeps
        # this debug preview alive long enough for its normal AI to attack; the
        # client does not force an action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL005_TEMPLATE)
            + ");true"
        )

        # Act: observe the authoritative rabbit chase before it closes to
        # attack range. This verifies the 8x5 partial-direction running atlas
        # through a real source consumer rather than a forced sprite URL.
        report["animal005_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL005_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal005-run-v2-with-original-directions")
                + "?"
            )
            + ")",
        )
        assert (
            "asset-revision=3"
            in report["animal005_run_consumer"]["render_intent"]["requested_url"]
        )
        animal005_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal005_run_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal005_run_sheet["status"] == 200, animal005_run_sheet
        assert animal005_run_sheet["content_type"] == "image/png", animal005_run_sheet
        assert animal005_run_sheet["cache_control"] == "no-cache", animal005_run_sheet
        assert (
            animal005_run_sheet["sha256"]
            == EXPECTED_ASSETS["animal005-run-v2-with-original-directions"][1]
        ), animal005_run_sheet
        report["animal005_run_sheet"] = animal005_run_sheet

        # Assert: the naturally attacking rabbit resolves the promoted
        # /Npc/动物/005攻击.Img atlas through the mutable no-cache endpoint.
        report["animal005_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL005_NAME)
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.source_hp>0&&t.source_hp<t.hp_max"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal005-attack-v2") + "?")
            + ")",
        )
        assert (
            0
            < report["animal005_attack_consumer"]["source_hp"]
            < report["animal005_attack_consumer"]["hp_max"]
        ), report["animal005_attack_consumer"]
        assert (
            "asset-revision=3"
            in report["animal005_attack_consumer"]["render_intent"]["requested_url"]
        )
        animal005_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal005_attack_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal005_attack_sheet["status"] == 200, animal005_attack_sheet
        assert animal005_attack_sheet["content_type"] == "image/png", (
            animal005_attack_sheet
        )
        assert animal005_attack_sheet["cache_control"] == "no-cache", (
            animal005_attack_sheet
        )
        assert (
            animal005_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal005-attack-v2"][1]
        ), animal005_attack_sheet
        report["animal005_attack_sheet"] = animal005_attack_sheet

        # Arrange: remove the restored starter pet through the ordinary
        # inventory UI after the promoted attack proofs. Clearing its
        # target is insufficient because an already queued hit can land after
        # the next one-HP preview is installed and steal the lethal attribution.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_npc004_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }

        # Arrange: after removing the pet, replace the live combat rabbit with
        # a one-HP instance of the canonical Huayu Cave spider. The fixture
        # controls health only; it does not force a death action, direction,
        # frame, or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL016_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL016_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal016_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal016_death_arranged"] = arranged_animal016_death

        # Assert: before combat changes the action, the living authoritative
        # spider naturally resolves the promoted mixed V2 standing atlas.
        assert (
            "/sprite/"
            + expected_sheet_id("animal016-stand-v2-with-original-direction")
            + "?"
            in arranged_animal016_death["target"]["render_intent"]["requested_url"]
        ), arranged_animal016_death
        assert (
            "asset-revision=3"
            in arranged_animal016_death["target"]["render_intent"]["requested_url"]
        )
        animal016_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal016_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal016_stand_sheet["status"] == 200, animal016_stand_sheet
        assert animal016_stand_sheet["content_type"] == "image/png", (
            animal016_stand_sheet
        )
        assert animal016_stand_sheet["cache_control"] == "no-cache", (
            animal016_stand_sheet
        )
        assert (
            animal016_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal016-stand-v2-with-original-direction"][1]
        ), animal016_stand_sheet
        report["animal016_stand_sheet"] = animal016_stand_sheet

        # Act: kill the real one-HP source consumer with an ordinary
        # FlatBuffers basic attack through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal016_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal016_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal016_death_action"]["result"] == "killed", report[
            "animal016_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL016_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal016-death-v2-with-original-directions")
                + "?"
            )
            + ");})()"
        )

        # Assert: the natural corpse projection resolves the exact mixed V2
        # 80-frame death atlas through the mutable no-cache endpoint.
        report["animal016_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal016_death_consumer"]["render_intent"]["requested_url"]
        )
        animal016_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal016_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal016_death_sheet["status"] == 200, animal016_death_sheet
        assert animal016_death_sheet["content_type"] == "image/png", (
            animal016_death_sheet
        )
        assert animal016_death_sheet["cache_control"] == "no-cache", (
            animal016_death_sheet
        )
        assert (
            animal016_death_sheet["sha256"]
            == EXPECTED_ASSETS["animal016-death-v2-with-original-directions"][1]
        ), animal016_death_sheet
        report["animal016_death_sheet"] = animal016_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the corpse with a one-HP canonical multi-eyed
        # spider while the starter pet remains detached. The fixture controls
        # health only; it does not force the death action, direction, frame,
        # or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL017_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL017_NAME)
            + "&&t.chr_file==='/char/地图/华东/花雨洞/多目狼蛛.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal017_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal017_death_arranged"] = arranged_animal017_death

        # Assert: the source-backed living spider naturally projects the newly
        # promoted 8x10 standing atlas before the ordinary attack kills it.
        assert (
            "/sprite/"
            + expected_sheet_id("animal017-stand-v2-with-original-direction")
            + "?"
            in arranged_animal017_death["target"]["render_intent"]["requested_url"]
        ), arranged_animal017_death
        assert (
            "asset-revision=3"
            in arranged_animal017_death["target"]["render_intent"]["requested_url"]
        ), arranged_animal017_death
        animal017_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal017_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal017_stand_sheet["status"] == 200, animal017_stand_sheet
        assert animal017_stand_sheet["content_type"] == "image/png", (
            animal017_stand_sheet
        )
        assert animal017_stand_sheet["cache_control"] == "no-cache", (
            animal017_stand_sheet
        )
        assert (
            animal017_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal017-stand-v2-with-original-direction"][1]
        ), animal017_stand_sheet
        report["animal017_stand_sheet"] = animal017_stand_sheet

        # Act: use the ordinary authoritative basic-attack path to kill the
        # source-backed consumer.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal017_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal017_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal017_death_action"]["result"] == "killed", report[
            "animal017_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL017_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal017-death-v2-with-original-directions")
                + "?"
            )
            + ");})()"
        )

        # Assert: the natural corpse projection resolves the exact 8x7 mixed
        # V2/original death atlas through the mutable no-cache endpoint.
        report["animal017_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal017_death_consumer"]["render_intent"]["requested_url"]
        )
        animal017_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal017_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal017_death_sheet["status"] == 200, animal017_death_sheet
        assert animal017_death_sheet["content_type"] == "image/png", (
            animal017_death_sheet
        )
        assert animal017_death_sheet["cache_control"] == "no-cache", (
            animal017_death_sheet
        )
        assert (
            animal017_death_sheet["sha256"]
            == EXPECTED_ASSETS["animal017-death-v2-with-original-directions"][1]
        ), animal017_death_sheet
        report["animal017_death_sheet"] = animal017_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the live combat rabbit with a one-HP canonical
        # Wushan grey bear while the starter pet is detached. The fixture
        # controls health only; it does not force the death action or URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL010_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL010_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal010_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal010_death_arranged"] = arranged_animal010_death

        # Assert: before combat, the ordinary one-HP bear naturally resolves
        # the exact promoted Animal010 standing atlas.
        assert (
            "asset-revision=3"
            in arranged_animal010_death["target"]["render_intent"]["requested_url"]
        )
        assert (
            "/sprite/" + expected_sheet_id("animal010-stand-v2") + "?"
            in arranged_animal010_death["target"]["render_intent"]["requested_url"]
        )
        animal010_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal010_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal010_stand_sheet["status"] == 200, animal010_stand_sheet
        assert animal010_stand_sheet["content_type"] == "image/png", (
            animal010_stand_sheet
        )
        assert animal010_stand_sheet["cache_control"] == "no-cache", (
            animal010_stand_sheet
        )
        assert (
            animal010_stand_sheet["sha256"] == EXPECTED_ASSETS["animal010-stand-v2"][1]
        ), animal010_stand_sheet
        report["animal010_stand_sheet"] = animal010_stand_sheet

        # Act: one ordinary FlatBuffers basic attack kills the source-backed
        # bear through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal010_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal010_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal010_death_action"]["result"] == "killed", report[
            "animal010_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL010_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal010-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # Animal010 death atlas through the mutable no-cache endpoint.
        report["animal010_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal010_death_consumer"]["render_intent"]["requested_url"]
        )
        animal010_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal010_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal010_death_sheet["status"] == 200, animal010_death_sheet
        assert animal010_death_sheet["content_type"] == "image/png", (
            animal010_death_sheet
        )
        assert animal010_death_sheet["cache_control"] == "no-cache", (
            animal010_death_sheet
        )
        assert (
            animal010_death_sheet["sha256"] == EXPECTED_ASSETS["animal010-death-v2"][1]
        ), animal010_death_sheet
        report["animal010_death_sheet"] = animal010_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the bear corpse with a one-HP canonical wild monkey
        # while the starter pet remains detached. Health is the only forced
        # fixture state; the client does not force the death action or URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL011_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL011_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal011_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal011_death_arranged"] = arranged_animal011_death

        # Assert: before combat, the ordinary one-HP monkey naturally resolves
        # the exact promoted Animal011 standing atlas. The fixture controls
        # health only; it does not force this action or sprite URL.
        animal011_stand_consumer = arranged_animal011_death["target"]
        assert (
            "asset-revision=3"
            in animal011_stand_consumer["render_intent"]["requested_url"]
        )
        assert (
            "/sprite/" + expected_sheet_id("animal011-stand-v2") + "?"
            in animal011_stand_consumer["render_intent"]["requested_url"]
        )
        animal011_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal011_stand_consumer["render_intent"]["requested_url"]),
        )
        assert animal011_stand_sheet["status"] == 200, animal011_stand_sheet
        assert animal011_stand_sheet["content_type"] == "image/png", (
            animal011_stand_sheet
        )
        assert animal011_stand_sheet["cache_control"] == "no-cache", (
            animal011_stand_sheet
        )
        assert (
            animal011_stand_sheet["sha256"] == EXPECTED_ASSETS["animal011-stand-v2"][1]
        ), animal011_stand_sheet
        report["animal011_stand_consumer"] = animal011_stand_consumer
        report["animal011_stand_sheet"] = animal011_stand_sheet

        # Act: one ordinary FlatBuffers basic attack kills the source-backed
        # monkey through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal011_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal011_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal011_death_action"]["result"] == "killed", report[
            "animal011_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL011_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal011-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # Animal011 death atlas through the mutable no-cache endpoint.
        report["animal011_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal011_death_consumer"]["render_intent"]["requested_url"]
        )
        animal011_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal011_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal011_death_sheet["status"] == 200, animal011_death_sheet
        assert animal011_death_sheet["content_type"] == "image/png", (
            animal011_death_sheet
        )
        assert animal011_death_sheet["cache_control"] == "no-cache", (
            animal011_death_sheet
        )
        assert (
            animal011_death_sheet["sha256"] == EXPECTED_ASSETS["animal011-death-v2"][1]
        ), animal011_death_sheet
        report["animal011_death_sheet"] = animal011_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the monkey corpse with a one-HP canonical green
        # crocodile while the starter pet remains detached. Health is the only
        # forced fixture state; the client does not force the death action or
        # sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL012_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL012_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal012-stand-v2") + "?")
            + ");})()"
        )
        arranged_animal012_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal012_death_arranged"] = arranged_animal012_death

        # Assert: the source-backed living crocodile naturally selects the
        # promoted Animal012 stand atlas before combat changes its action.
        report["animal012_stand_consumer"] = arranged_animal012_death["target"]
        assert (
            "asset-revision=3"
            in report["animal012_stand_consumer"]["render_intent"]["requested_url"]
        )
        animal012_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal012_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal012_stand_sheet["status"] == 200, animal012_stand_sheet
        assert animal012_stand_sheet["content_type"] == "image/png", (
            animal012_stand_sheet
        )
        assert animal012_stand_sheet["cache_control"] == "no-cache", (
            animal012_stand_sheet
        )
        assert (
            animal012_stand_sheet["sha256"] == EXPECTED_ASSETS["animal012-stand-v2"][1]
        ), animal012_stand_sheet
        report["animal012_stand_sheet"] = animal012_stand_sheet

        # Act: one ordinary FlatBuffers basic attack kills the source-backed
        # crocodile through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal012_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal012_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal012_death_action"]["result"] == "killed", report[
            "animal012_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL012_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal012-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # Animal012 death atlas through the mutable no-cache endpoint.
        report["animal012_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal012_death_consumer"]["render_intent"]["requested_url"]
        )
        animal012_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal012_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal012_death_sheet["status"] == 200, animal012_death_sheet
        assert animal012_death_sheet["content_type"] == "image/png", (
            animal012_death_sheet
        )
        assert animal012_death_sheet["cache_control"] == "no-cache", (
            animal012_death_sheet
        )
        assert (
            animal012_death_sheet["sha256"] == EXPECTED_ASSETS["animal012-death-v2"][1]
        ), animal012_death_sheet
        report["animal012_death_sheet"] = animal012_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the crocodile corpse with a one-HP instance of the
        # canonical hippo while the starter pet remains detached. The fixture
        # controls health only; it does not force a death action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL013_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL013_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal013-stand-v2") + "?")
            + ");})()"
        )
        report["animal013_stand_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal013_stand_consumer"]["render_intent"]["requested_url"]
        )
        animal013_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal013_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal013_stand_sheet["status"] == 200, animal013_stand_sheet
        assert animal013_stand_sheet["content_type"] == "image/png", (
            animal013_stand_sheet
        )
        assert animal013_stand_sheet["cache_control"] == "no-cache", (
            animal013_stand_sheet
        )
        assert (
            animal013_stand_sheet["sha256"] == EXPECTED_ASSETS["animal013-stand-v2"][1]
        ), animal013_stand_sheet
        report["animal013_stand_sheet"] = animal013_stand_sheet
        arranged_animal013_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal013_death_arranged"] = arranged_animal013_death

        # Act: one ordinary FlatBuffers basic attack kills the source-backed
        # hippo through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal013_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal013_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal013_death_action"]["result"] == "killed", report[
            "animal013_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL013_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal013-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 56-frame Animal013 death atlas through the mutable no-cache endpoint.
        report["animal013_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal013_death_consumer"]["render_intent"]["requested_url"]
        )
        animal013_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal013_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal013_death_sheet["status"] == 200, animal013_death_sheet
        assert animal013_death_sheet["content_type"] == "image/png", (
            animal013_death_sheet
        )
        assert animal013_death_sheet["cache_control"] == "no-cache", (
            animal013_death_sheet
        )
        assert (
            animal013_death_sheet["sha256"] == EXPECTED_ASSETS["animal013-death-v2"][1]
        ), animal013_death_sheet
        report["animal013_death_sheet"] = animal013_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the hippo corpse with a one-HP instance of the same
        # canonical wild-elephant consumer whose ordinary combat projection
        # already proved the attack atlas above. The starter pet remains
        # detached, and the fixture controls health only.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL015_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL015_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal015-stand-v2") + "?")
            + ");})()"
        )
        arranged_animal015_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal015_death_arranged"] = arranged_animal015_death

        # Assert: the source-backed one-HP fixture naturally projects the exact
        # promoted standing atlas before the ordinary attack changes its state.
        assert (
            "asset-revision=3"
            in arranged_animal015_death["target"]["render_intent"]["requested_url"]
        )
        animal015_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal015_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal015_stand_sheet["status"] == 200, animal015_stand_sheet
        assert animal015_stand_sheet["content_type"] == "image/png", (
            animal015_stand_sheet
        )
        assert animal015_stand_sheet["cache_control"] == "no-cache", (
            animal015_stand_sheet
        )
        assert (
            animal015_stand_sheet["sha256"] == EXPECTED_ASSETS["animal015-stand-v2"][1]
        ), animal015_stand_sheet
        report["animal015_stand_sheet"] = animal015_stand_sheet

        # Act: one ordinary FlatBuffers basic attack kills the source-backed
        # elephant through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal015_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal015_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal015_death_action"]["result"] == "killed", report[
            "animal015_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL015_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal015-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 80-frame Animal015 death atlas through the mutable no-cache endpoint.
        report["animal015_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal015_death_consumer"]["render_intent"]["requested_url"]
        )
        animal015_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal015_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal015_death_sheet["status"] == 200, animal015_death_sheet
        assert animal015_death_sheet["content_type"] == "image/png", (
            animal015_death_sheet
        )
        assert animal015_death_sheet["cache_control"] == "no-cache", (
            animal015_death_sheet
        )
        assert (
            animal015_death_sheet["sha256"] == EXPECTED_ASSETS["animal015-death-v2"][1]
        ), animal015_death_sheet
        report["animal015_death_sheet"] = animal015_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: replace the live combat leopard with a one-HP instance of
        # the same canonical 桐柏山花斑豹 consumer while the starter pet is
        # detached. The fixture controls health only; it does not force a
        # death action or sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL009_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL009_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal009-stand-v2") + "?")
            + ");})()"
        )
        arranged_animal009_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal009_death_arranged"] = arranged_animal009_death

        # Assert: before combat, the ordinary one-HP preview naturally resolves
        # the exact promoted Animal009 standing atlas. This catches a missing or
        # stale idle sheet before the later death-action assertion can pass.
        assert (
            "asset-revision=3"
            in arranged_animal009_death["target"]["render_intent"]["requested_url"]
        )
        animal009_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal009_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal009_stand_sheet["status"] == 200, animal009_stand_sheet
        assert animal009_stand_sheet["content_type"] == "image/png", (
            animal009_stand_sheet
        )
        assert animal009_stand_sheet["cache_control"] == "no-cache", (
            animal009_stand_sheet
        )
        assert (
            animal009_stand_sheet["sha256"] == EXPECTED_ASSETS["animal009-stand-v2"][1]
        ), animal009_stand_sheet
        report["animal009_stand_sheet"] = animal009_stand_sheet

        # Act: one ordinary FlatBuffers basic attack kills the source-backed
        # leopard through the authoritative combat path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal009_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal009_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal009_death_action"]["result"] == "killed", report[
            "animal009_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL009_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal009-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # Animal009 death atlas through the mutable no-cache endpoint.
        report["animal009_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal009_death_consumer"]["render_intent"]["requested_url"]
        )
        animal009_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal009_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal009_death_sheet["status"] == 200, animal009_death_sheet
        assert animal009_death_sheet["content_type"] == "image/png", (
            animal009_death_sheet
        )
        assert animal009_death_sheet["cache_control"] == "no-cache", (
            animal009_death_sheet
        )
        assert (
            animal009_death_sheet["sha256"] == EXPECTED_ASSETS["animal009-death-v2"][1]
        ), animal009_death_sheet
        report["animal009_death_sheet"] = animal009_death_sheet
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )

        # Arrange: install a one-HP canonical Hangzhou rabbit after removing
        # the starter pet. The live actor must naturally consume the promoted
        # standing action before the ordinary attack reaches its death action.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL005_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL005_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal005-stand-v2") + "?")
            + ");})()"
        )
        arranged_animal005_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal005_death_arranged"] = arranged_animal005_death
        assert (
            "asset-revision=3"
            in arranged_animal005_death["target"]["render_intent"]["requested_url"]
        )
        animal005_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal005_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal005_stand_sheet["status"] == 200, animal005_stand_sheet
        assert animal005_stand_sheet["content_type"] == "image/png", (
            animal005_stand_sheet
        )
        assert animal005_stand_sheet["cache_control"] == "no-cache", (
            animal005_stand_sheet
        )
        assert (
            animal005_stand_sheet["sha256"] == EXPECTED_ASSETS["animal005-stand-v2"][1]
        ), animal005_stand_sheet
        report["animal005_stand_sheet"] = animal005_stand_sheet

        # Act: kill the real one-HP rabbit consumer through the ordinary
        # authoritative player basic-attack route.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal005_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal005_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal005_death_action"]["result"] == "killed", report[
            "animal005_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL005_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal005-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # Animal005 death atlas through the mutable no-cache endpoint.
        report["animal005_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal005_death_consumer"]["render_intent"]["requested_url"]
        )
        animal005_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal005_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal005_death_sheet["status"] == 200, animal005_death_sheet
        assert animal005_death_sheet["content_type"] == "image/png", (
            animal005_death_sheet
        )
        assert animal005_death_sheet["cache_control"] == "no-cache", (
            animal005_death_sheet
        )
        assert (
            animal005_death_sheet["sha256"] == EXPECTED_ASSETS["animal005-death-v2"][1]
        ), animal005_death_sheet
        report["animal005_death_sheet"] = animal005_death_sheet

        # Arrange: install a one-HP canonical 四角鹿 after removing the
        # starter pet. The live actor must naturally consume the promoted
        # standing action before the lethal transition selects the promoted
        # death action; the client does not force either sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL006_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL006_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal006-stand-v2") + "?")
            + ");})()"
        )
        arranged_animal006_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal006_death_arranged"] = arranged_animal006_death
        assert (
            "asset-revision=3"
            in arranged_animal006_death["target"]["render_intent"]["requested_url"]
        )
        animal006_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal006_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal006_stand_sheet["status"] == 200, animal006_stand_sheet
        assert animal006_stand_sheet["content_type"] == "image/png", (
            animal006_stand_sheet
        )
        assert animal006_stand_sheet["cache_control"] == "no-cache", (
            animal006_stand_sheet
        )
        assert (
            animal006_stand_sheet["sha256"] == EXPECTED_ASSETS["animal006-stand-v2"][1]
        ), animal006_stand_sheet
        report["animal006_stand_sheet"] = animal006_stand_sheet

        # Act: kill the real one-HP 四角鹿 through the ordinary authoritative
        # player basic-attack route.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal006_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal006_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal006_death_action"]["result"] == "killed", report[
            "animal006_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL006_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal006-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 8x10 Animal006 death atlas through the mutable no-cache endpoint.
        report["animal006_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal006_death_consumer"]["render_intent"]["requested_url"]
        )
        animal006_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal006_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal006_death_sheet["status"] == 200, animal006_death_sheet
        assert animal006_death_sheet["content_type"] == "image/png", (
            animal006_death_sheet
        )
        assert animal006_death_sheet["cache_control"] == "no-cache", (
            animal006_death_sheet
        )
        assert (
            animal006_death_sheet["sha256"] == EXPECTED_ASSETS["animal006-death-v2"][1]
        ), animal006_death_sheet
        report["animal006_death_sheet"] = animal006_death_sheet

        # Arrange: install a one-HP canonical 斑纹虎. The live actor must
        # naturally consume the already-promoted standing action before the
        # lethal transition selects the new death action; neither sprite URL
        # is forced by the client.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL008_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL008_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal008-stand-v2") + "?")
            + ");})()"
        )
        arranged_animal008_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal008_death_arranged"] = arranged_animal008_death
        assert (
            "asset-revision=3"
            in arranged_animal008_death["target"]["render_intent"]["requested_url"]
        )
        animal008_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                arranged_animal008_death["target"]["render_intent"]["requested_url"]
            ),
        )
        assert animal008_stand_sheet["status"] == 200, animal008_stand_sheet
        assert animal008_stand_sheet["content_type"] == "image/png", (
            animal008_stand_sheet
        )
        assert animal008_stand_sheet["cache_control"] == "no-cache", (
            animal008_stand_sheet
        )
        assert (
            animal008_stand_sheet["sha256"] == EXPECTED_ASSETS["animal008-stand-v2"][1]
        ), animal008_stand_sheet
        report["animal008_stand_sheet"] = animal008_stand_sheet

        # Act: kill the real one-HP tiger through the ordinary authoritative
        # player basic-attack route.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal008_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal008_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal008_death_action"]["result"] == "killed", report[
            "animal008_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL008_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal008-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # Animal008 death atlas through the mutable no-cache endpoint.
        report["animal008_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["animal008_death_consumer"]["render_intent"]["requested_url"]
        )
        animal008_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["animal008_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert animal008_death_sheet["status"] == 200, animal008_death_sheet
        assert animal008_death_sheet["content_type"] == "image/png", (
            animal008_death_sheet
        )
        assert animal008_death_sheet["cache_control"] == "no-cache", (
            animal008_death_sheet
        )
        assert (
            animal008_death_sheet["sha256"] == EXPECTED_ASSETS["animal008-death-v2"][1]
        ), animal008_death_sheet
        report["animal008_death_sheet"] = animal008_death_sheet

        # Arrange: install a one-HP canonical 王二麻子 after removing the
        # starter pet. The fixture controls setup only; the lethal transition
        # still uses the ordinary authoritative player basic-attack route.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + TASK007_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK007_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task007-stand-v2") + "?")
            + ");})()"
        )
        arranged_task007_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["task007_death_arranged"] = arranged_task007_death

        # Assert: before combat, the authoritative one-HP 王二麻子 naturally
        # projects the exact promoted standing atlas.
        report["task007_stand_consumer"] = arranged_task007_death["target"]
        assert (
            "asset-revision=3"
            in report["task007_stand_consumer"]["render_intent"]["requested_url"]
        )
        task007_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task007_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task007_stand_sheet["status"] == 200, task007_stand_sheet
        assert task007_stand_sheet["content_type"] == "image/png", task007_stand_sheet
        assert task007_stand_sheet["cache_control"] == "no-cache", task007_stand_sheet
        assert (
            task007_stand_sheet["sha256"] == EXPECTED_ASSETS["task007-stand-v2"][1]
        ), task007_stand_sheet
        report["task007_stand_sheet"] = task007_stand_sheet

        # Act: kill the real one-HP 王二麻子 consumer with a normal player attack.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_task007_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["task007_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["task007_death_action"]["result"] == "killed", report[
            "task007_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK007_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task007-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # Task007 death atlas through the mutable no-cache endpoint.
        report["task007_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["task007_death_consumer"]["render_intent"]["requested_url"]
        )
        task007_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task007_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task007_death_sheet["status"] == 200, task007_death_sheet
        assert task007_death_sheet["content_type"] == "image/png", task007_death_sheet
        assert task007_death_sheet["cache_control"] == "no-cache", task007_death_sheet
        assert (
            task007_death_sheet["sha256"] == EXPECTED_ASSETS["task007-death-v2"][1]
        ), task007_death_sheet
        report["task007_death_sheet"] = task007_death_sheet

        # Arrange: install a one-HP canonical 盖喜 after removing the starter
        # pet. The fixture controls only setup; the lethal transition still
        # uses the ordinary authoritative player basic-attack route.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + TASK004_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK004_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task004-stand-v2") + "?")
            + ");})()"
        )
        arranged_task004_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["task004_death_arranged"] = arranged_task004_death

        # Assert: the authoritative one-HP setup naturally projects the exact
        # promoted Task004 standing sheet before any lethal action occurs.
        report["task004_stand_consumer"] = arranged_task004_death["target"]
        assert (
            "asset-revision=3"
            in report["task004_stand_consumer"]["render_intent"]["requested_url"]
        )
        task004_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task004_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task004_stand_sheet["status"] == 200, task004_stand_sheet
        assert task004_stand_sheet["content_type"] == "image/png", task004_stand_sheet
        assert task004_stand_sheet["cache_control"] == "no-cache", task004_stand_sheet
        assert (
            task004_stand_sheet["sha256"] == EXPECTED_ASSETS["task004-stand-v2"][1]
        ), task004_stand_sheet
        report["task004_stand_sheet"] = task004_stand_sheet

        # Act: kill the real one-HP 盖喜 consumer with a normal player attack.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_task004_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["task004_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["task004_death_action"]["result"] == "killed", report[
            "task004_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK004_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task004-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 80-frame Task004 death atlas through the mutable no-cache endpoint.
        report["task004_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["task004_death_consumer"]["render_intent"]["requested_url"]
        )
        task004_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task004_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task004_death_sheet["status"] == 200, task004_death_sheet
        assert task004_death_sheet["content_type"] == "image/png", task004_death_sheet
        assert task004_death_sheet["cache_control"] == "no-cache", task004_death_sheet
        assert (
            task004_death_sheet["sha256"] == EXPECTED_ASSETS["task004-death-v2"][1]
        ), task004_death_sheet
        report["task004_death_sheet"] = task004_death_sheet

        # Arrange: install a one-HP canonical 刑无量 while the starter pet is
        # detached. The fixture only arranges state; the lethal transition
        # remains an ordinary authoritative player basic attack.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + TASK005_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK005_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite';})()"
        )
        arranged_task005_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["task005_death_arranged"] = arranged_task005_death

        # Assert: before combat, the authoritative one-HP 刑无量 naturally
        # projects its promoted standing action; no client action or URL is
        # forced by this gate.
        report["task005_stand_consumer"] = arranged_task005_death["target"]
        assert report["task005_stand_consumer"]["render_intent"]["action"] == "站立"
        assert (
            "/sprite/" + expected_sheet_id("task005-stand-v2") + "?"
            in report["task005_stand_consumer"]["render_intent"]["requested_url"]
        )
        assert (
            "asset-revision=3"
            in report["task005_stand_consumer"]["render_intent"]["requested_url"]
        )
        task005_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task005_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task005_stand_sheet["status"] == 200, task005_stand_sheet
        assert task005_stand_sheet["content_type"] == "image/png", task005_stand_sheet
        assert task005_stand_sheet["cache_control"] == "no-cache", task005_stand_sheet
        assert (
            task005_stand_sheet["sha256"] == EXPECTED_ASSETS["task005-stand-v2"][1]
        ), task005_stand_sheet
        report["task005_stand_sheet"] = task005_stand_sheet

        # Act: kill the real one-HP 刑无量 consumer with a normal player attack.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_task005_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["task005_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["task005_death_action"]["result"] == "killed", report[
            "task005_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK005_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task005-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 80-frame Task005 death atlas through the mutable no-cache endpoint.
        report["task005_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["task005_death_consumer"]["render_intent"]["requested_url"]
        )
        task005_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task005_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task005_death_sheet["status"] == 200, task005_death_sheet
        assert task005_death_sheet["content_type"] == "image/png", task005_death_sheet
        assert task005_death_sheet["cache_control"] == "no-cache", task005_death_sheet
        assert (
            task005_death_sheet["sha256"] == EXPECTED_ASSETS["task005-death-v2"][1]
        ), task005_death_sheet
        report["task005_death_sheet"] = task005_death_sheet

        # Arrange: install a one-HP canonical 强盗无踪 while the starter pet is
        # detached. The fixture controls setup only; the lethal transition uses
        # the ordinary authoritative player basic-attack route.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + TASK006_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK006_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_task006_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["task006_death_arranged"] = arranged_task006_death

        # Assert: before combat, the authoritative one-HP 强盗无踪 naturally
        # projects its promoted standing action; no client action or URL is
        # forced by this gate.
        report["task006_stand_consumer"] = arranged_task006_death["target"]
        assert report["task006_stand_consumer"]["render_intent"]["action"] == "站立"
        assert (
            "/sprite/" + expected_sheet_id("task006-stand-v2") + "?"
            in report["task006_stand_consumer"]["render_intent"]["requested_url"]
        )
        assert (
            "asset-revision=3"
            in report["task006_stand_consumer"]["render_intent"]["requested_url"]
        )
        task006_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task006_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task006_stand_sheet["status"] == 200, task006_stand_sheet
        assert task006_stand_sheet["content_type"] == "image/png", task006_stand_sheet
        assert task006_stand_sheet["cache_control"] == "no-cache", task006_stand_sheet
        assert (
            task006_stand_sheet["sha256"] == EXPECTED_ASSETS["task006-stand-v2"][1]
        ), task006_stand_sheet
        report["task006_stand_sheet"] = task006_stand_sheet

        # Act: kill the real one-HP 强盗无踪 consumer with a normal player attack.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_task006_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["task006_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["task006_death_action"]["result"] == "killed", report[
            "task006_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK006_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task006-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 80-frame Task006 death atlas through the mutable no-cache endpoint.
        report["task006_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["task006_death_consumer"]["render_intent"]["requested_url"]
        )
        task006_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task006_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task006_death_sheet["status"] == 200, task006_death_sheet
        assert task006_death_sheet["content_type"] == "image/png", task006_death_sheet
        assert task006_death_sheet["cache_control"] == "no-cache", task006_death_sheet
        assert (
            task006_death_sheet["sha256"] == EXPECTED_ASSETS["task006-death-v2"][1]
        ), task006_death_sheet
        report["task006_death_sheet"] = task006_death_sheet

        # Arrange: install a one-HP canonical 赵虎 after removing the starter
        # pet. The fixture controls only setup; the lethal transition still
        # uses the ordinary authoritative player basic-attack route.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + TASK003_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK003_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_task003_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["task003_death_arranged"] = arranged_task003_death

        # Act: kill the real one-HP 赵虎 consumer with a normal player attack.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_task003_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["task003_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["task003_death_action"]["result"] == "killed", report[
            "task003_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK003_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task003-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 80-frame Task003 death atlas through the mutable no-cache endpoint.
        report["task003_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["task003_death_consumer"]["render_intent"]["requested_url"]
        )
        task003_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task003_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task003_death_sheet["status"] == 200, task003_death_sheet
        assert task003_death_sheet["content_type"] == "image/png", task003_death_sheet
        assert task003_death_sheet["cache_control"] == "no-cache", task003_death_sheet
        assert (
            task003_death_sheet["sha256"] == EXPECTED_ASSETS["task003-death-v2"][1]
        ), task003_death_sheet
        report["task003_death_sheet"] = task003_death_sheet

        # Arrange: install a one-HP canonical 树精 consumer after removing the
        # pet. The fixture controls only HP/setup; the lethal transition still
        # travels through the normal authoritative player basic-attack route.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + TASK001_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK001_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立';})()"
        )
        arranged_task001_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["task001_death_arranged"] = arranged_task001_death

        # Assert: the ordinary one-HP setup first projects the newly promoted
        # Task001 standing action. This binds the exact canonical tree-spirit
        # consumer to the selected atlas before any lethal transition occurs.
        report["task001_stand_consumer"] = arranged_task001_death["target"]
        assert (
            "/sprite/" + expected_sheet_id("task001-stand-v2") + "?"
            in report["task001_stand_consumer"]["render_intent"]["requested_url"]
        ), report["task001_stand_consumer"]
        assert (
            "asset-revision=3"
            in report["task001_stand_consumer"]["render_intent"]["requested_url"]
        )
        task001_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task001_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task001_stand_sheet["status"] == 200, task001_stand_sheet
        assert task001_stand_sheet["content_type"] == "image/png", task001_stand_sheet
        assert task001_stand_sheet["cache_control"] == "no-cache", task001_stand_sheet
        assert (
            task001_stand_sheet["sha256"] == EXPECTED_ASSETS["task001-stand-v2"][1]
        ), task001_stand_sheet
        report["task001_stand_sheet"] = task001_stand_sheet

        # Act: kill the real tree-spirit consumer with an ordinary attack.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_task001_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["task001_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["task001_death_action"]["result"] == "killed", report[
            "task001_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(TASK001_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("task001-death-v2") + "?")
            + ");})()"
        )

        # Assert: the live corpse projection selects and serves the exact
        # promoted 80-frame Task001 V2 death atlas with mutable no-cache rules.
        report["task001_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["task001_death_consumer"]["render_intent"]["requested_url"]
        )
        task001_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["task001_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert task001_death_sheet["status"] == 200, task001_death_sheet
        assert task001_death_sheet["content_type"] == "image/png", task001_death_sheet
        assert task001_death_sheet["cache_control"] == "no-cache", task001_death_sheet
        assert (
            task001_death_sheet["sha256"] == EXPECTED_ASSETS["task001-death-v2"][1]
        ), task001_death_sheet
        report["task001_death_sheet"] = task001_death_sheet

        # Install a one-HP consumer of the same source /Char/人物/004.chr. The
        # debug fixture only controls setup; the lethal hit still travels
        # through the ordinary authoritative basic-attack path.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + NPC004_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(NPC004_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc004-stand-v2") + "?")
            + ");})()"
        )
        arranged_npc004_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["npc004_death_arranged"] = arranged_npc004_death

        # Assert: the ordinary one-HP NPC004 setup is first rendered through
        # the exact approved standing atlas. This proves the runtime consumer,
        # not merely the standalone file endpoint, selected the new V2 bytes.
        report["npc004_stand_consumer"] = arranged_npc004_death["target"]
        assert (
            "asset-revision=3"
            in report["npc004_stand_consumer"]["render_intent"]["requested_url"]
        )
        npc004_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc004_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc004_stand_sheet["status"] == 200, npc004_stand_sheet
        assert npc004_stand_sheet["content_type"] == "image/png", npc004_stand_sheet
        assert npc004_stand_sheet["cache_control"] == "no-cache", npc004_stand_sheet
        assert npc004_stand_sheet["sha256"] == EXPECTED_ASSETS["npc004-stand-v2"][1], (
            npc004_stand_sheet
        )
        report["npc004_stand_sheet"] = npc004_stand_sheet

        # Act: kill the one-HP source actor with the normal player attack.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_npc004_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["npc004_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["npc004_death_action"]["result"] == "killed", report[
            "npc004_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(NPC004_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc004-death-v2") + "?")
            + ");})()"
        )

        # Assert: the real dead NPC004 consumer resolves the exact approved
        # 72-frame V2 death atlas through the mutable no-cache endpoint.
        report["npc004_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["npc004_death_consumer"]["render_intent"]["requested_url"]
        )
        npc004_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc004_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc004_death_sheet["status"] == 200, npc004_death_sheet
        assert npc004_death_sheet["content_type"] == "image/png", npc004_death_sheet
        assert npc004_death_sheet["cache_control"] == "no-cache", npc004_death_sheet
        assert npc004_death_sheet["sha256"] == EXPECTED_ASSETS["npc004-death-v2"][1], (
            npc004_death_sheet
        )
        report["npc004_death_sheet"] = npc004_death_sheet

        # Arrange: replace the dead NPC004 fixture with a one-HP ordinary
        # consumer of /Char/人物/005.chr. 衡山匪王 is one of the nine exact
        # canonical consumers recorded by the immutable selection package.
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + NPC005_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(NPC005_NAME)
            + "&&t.source_hp===1&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc005-stand-v2") + "?")
            + ");})()"
        )
        arranged_npc005_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["npc005_death_arranged"] = arranged_npc005_death

        # Assert: before the lethal action, the same exact NPC005 consumer is
        # already projecting the selected 80-frame standing atlas.
        report["npc005_stand_consumer"] = arranged_npc005_death["target"]
        assert (
            "asset-revision=3"
            in report["npc005_stand_consumer"]["render_intent"]["requested_url"]
        )
        npc005_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc005_stand_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc005_stand_sheet["status"] == 200, npc005_stand_sheet
        assert npc005_stand_sheet["content_type"] == "image/png", npc005_stand_sheet
        assert npc005_stand_sheet["cache_control"] == "no-cache", npc005_stand_sheet
        assert npc005_stand_sheet["sha256"] == EXPECTED_ASSETS["npc005-stand-v2"][1], (
            npc005_stand_sheet
        )
        report["npc005_stand_sheet"] = npc005_stand_sheet

        # Act: send one normal authoritative player attack through the same
        # combat route used by ordinary gameplay.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_npc005_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["npc005_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["npc005_death_action"]["result"] == "killed", report[
            "npc005_death_action"
        ]

        # Assert: the real corpse projection resolves the exact source-proven
        # 80-frame NPC005 V2 atlas through the mutable no-cache endpoint.
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(NPC005_NAME)
            + "&&t.source_hp===0&&t.has_sprite===true&&t.rendered_as==='sprite'"
            + "&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("npc005-death-v2") + "?")
            + ");})()"
        )
        report["npc005_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        assert (
            "asset-revision=3"
            in report["npc005_death_consumer"]["render_intent"]["requested_url"]
        )
        npc005_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(
                report["npc005_death_consumer"]["render_intent"]["requested_url"]
            ),
        )
        assert npc005_death_sheet["status"] == 200, npc005_death_sheet
        assert npc005_death_sheet["content_type"] == "image/png", npc005_death_sheet
        assert npc005_death_sheet["cache_control"] == "no-cache", npc005_death_sheet
        assert npc005_death_sheet["sha256"] == EXPECTED_ASSETS["npc005-death-v2"][1], (
            npc005_death_sheet
        )
        report["npc005_death_sheet"] = npc005_death_sheet

        # Arrange: run the new target only after the existing actor matrix so
        # its combat fixture cannot perturb any established downstream chase.
        # The previous one-HP fixture intentionally leaves the starter pet in
        # the bag, so restore it through the ordinary inventory UI before the
        # pet-combat preview. The server then owns the 桃花岛刺猬's approach
        # and attack; the browser never assigns an action or sprite frame.
        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_for_animal038_attack"] = True
        animal038_fixture_ground = click_clear_ground(browser)
        report["animal038_fixture_click"] = animal038_fixture_ground["viewport"]
        report["animal038_fixture_ground"] = animal038_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL038_TEMPLATE)
            + ");true"
        )

        # Act: first observe the server-owned 刺猬 closing range through its
        # canonical running action. The browser does not choose its movement,
        # direction, frame, position, or sprite URL.
        report["animal038_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL038_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/桃花岛/刺猬.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal038-run-v2") + "?")
            + ")",
        )

        # Assert: the natural running request addresses one of the exact 72
        # source frames and the mutable endpoint serves the installed V2 atlas.
        animal038_run_url = report["animal038_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal038_run_url
        animal038_run_query = dict(parse_qsl(urlsplit(animal038_run_url).query))
        assert animal038_run_query["fw"] == "240"
        assert animal038_run_query["fh"] == "180"
        assert animal038_run_query["cols"] == "9"
        assert animal038_run_query["rows"] == "8"
        assert 0 <= int(animal038_run_query["d"]) < 8
        assert 0 <= int(animal038_run_query["f"]) < 9
        animal038_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal038_run_url),
        )
        assert animal038_run_sheet["status"] == 200, animal038_run_sheet
        assert animal038_run_sheet["content_type"] == "image/png", animal038_run_sheet
        assert animal038_run_sheet["cache_control"] == "no-cache", animal038_run_sheet
        assert (
            animal038_run_sheet["sha256"] == EXPECTED_ASSETS["animal038-run-v2"][1]
        ), animal038_run_sheet
        report["animal038_run_sheet"] = animal038_run_sheet

        # Act: wait for the authoritative 刺猬 to close range and naturally
        # select the source-backed attack projection.
        report["animal038_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL038_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/桃花岛/刺猬.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal038-attack-v2") + "?")
            + ")",
        )

        # Assert: the natural request addresses one of the exact 72 source
        # frames and the mutable endpoint serves the installed V2 atlas bytes.
        animal038_attack_url = report["animal038_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal038_attack_url
        animal038_attack_query = dict(parse_qsl(urlsplit(animal038_attack_url).query))
        assert animal038_attack_query["fw"] == "240"
        assert animal038_attack_query["fh"] == "180"
        assert animal038_attack_query["cols"] == "9"
        assert animal038_attack_query["rows"] == "8"
        assert 0 <= int(animal038_attack_query["d"]) < 8
        assert 0 <= int(animal038_attack_query["f"]) < 9
        animal038_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal038_attack_url),
        )
        assert animal038_attack_sheet["status"] == 200, animal038_attack_sheet
        assert animal038_attack_sheet["content_type"] == "image/png", (
            animal038_attack_sheet
        )
        assert animal038_attack_sheet["cache_control"] == "no-cache", (
            animal038_attack_sheet
        )
        assert (
            animal038_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal038-attack-v2"][1]
        ), animal038_attack_sheet
        report["animal038_attack_sheet"] = animal038_attack_sheet

        # Arrange: detach the starter pet before replacing the combat fixture
        # with the same canonical 刺猬 at one HP. This prevents a queued pet
        # strike from racing the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal038_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL038_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL038_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/桃花岛/刺猬.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps(
                "/sprite/"
                + expected_sheet_id("animal038-stand-v2-with-original-direction")
                + "?"
            )
            + ");})()"
        )
        arranged_animal038_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal038_death_arranged"] = arranged_animal038_death

        # Assert: before combat, the authoritative one-HP 刺猬 naturally
        # projects the exact mixed standing atlas. Direction zero remains the
        # canonical original while directions one through seven are V2.
        report["animal038_stand_consumer"] = arranged_animal038_death["target"]
        animal038_stand_url = report["animal038_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal038_stand_url
        animal038_stand_query = dict(parse_qsl(urlsplit(animal038_stand_url).query))
        assert animal038_stand_query["fw"] == "240"
        assert animal038_stand_query["fh"] == "180"
        assert animal038_stand_query["cols"] == "9"
        assert animal038_stand_query["rows"] == "8"
        assert 0 <= int(animal038_stand_query["d"]) < 8
        assert 0 <= int(animal038_stand_query["f"]) < 9
        animal038_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal038_stand_url),
        )
        assert animal038_stand_sheet["status"] == 200, animal038_stand_sheet
        assert animal038_stand_sheet["content_type"] == "image/png", (
            animal038_stand_sheet
        )
        assert animal038_stand_sheet["cache_control"] == "no-cache", (
            animal038_stand_sheet
        )
        assert (
            animal038_stand_sheet["sha256"]
            == EXPECTED_ASSETS["animal038-stand-v2-with-original-direction"][1]
        ), animal038_stand_sheet
        report["animal038_stand_sheet"] = animal038_stand_sheet

        # Act: kill the real one-HP source consumer through the ordinary
        # FlatBuffers player basic-attack path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal038_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal038_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal038_death_action"]["result"] == "killed", report[
            "animal038_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL038_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/桃花岛/刺猬.chr'"
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal038-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse resolves the exact promoted
        # 72-frame death atlas through the mutable no-cache sheet endpoint.
        report["animal038_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal038_death_url = report["animal038_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal038_death_url
        animal038_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal038_death_url),
        )
        assert animal038_death_sheet["status"] == 200, animal038_death_sheet
        assert animal038_death_sheet["content_type"] == "image/png", (
            animal038_death_sheet
        )
        assert animal038_death_sheet["cache_control"] == "no-cache", (
            animal038_death_sheet
        )
        assert (
            animal038_death_sheet["sha256"] == EXPECTED_ASSETS["animal038-death-v2"][1]
        ), animal038_death_sheet
        report["animal038_death_sheet"] = animal038_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal038_death"] = True

        # Arrange: move the player back to a neutral standing state, then ask
        # the server to create the canonical 天目山狂牛 combat fixture. The
        # browser does not assign the actor action, direction, frame, or URL.
        animal039_fixture_ground = click_clear_ground(browser)
        report["animal039_fixture_click"] = animal039_fixture_ground["viewport"]
        report["animal039_fixture_ground"] = animal039_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL039_TEMPLATE)
            + ");true"
        )

        # Act: first observe the server-owned 狂牛 closing range through its
        # canonical running action. The browser does not choose its movement,
        # direction, frame, position, or sprite URL.
        report["animal039_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL039_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal039-run-v2") + "?")
            + ")",
        )

        # Assert: the natural running request addresses one of the exact 80
        # source frames and the mutable endpoint serves the installed V2 atlas.
        animal039_run_url = report["animal039_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal039_run_url
        animal039_run_query = dict(parse_qsl(urlsplit(animal039_run_url).query))
        assert animal039_run_query["fw"] == "240"
        assert animal039_run_query["fh"] == "180"
        assert animal039_run_query["cols"] == "10"
        assert animal039_run_query["rows"] == "8"
        assert 0 <= int(animal039_run_query["d"]) < 8
        assert 0 <= int(animal039_run_query["f"]) < 10
        animal039_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal039_run_url),
        )
        assert animal039_run_sheet["status"] == 200, animal039_run_sheet
        assert animal039_run_sheet["content_type"] == "image/png", animal039_run_sheet
        assert animal039_run_sheet["cache_control"] == "no-cache", animal039_run_sheet
        assert (
            animal039_run_sheet["sha256"] == EXPECTED_ASSETS["animal039-run-v2"][1]
        ), animal039_run_sheet
        report["animal039_run_sheet"] = animal039_run_sheet

        # Act: observe the server-owned 狂牛 entering its natural attack state.
        report["animal039_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL039_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal039-attack-v2") + "?")
            + ")",
        )

        # Assert: geometry and no-cache bytes must match the audited V2 atlas.
        animal039_attack_url = report["animal039_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal039_attack_url
        animal039_attack_query = dict(parse_qsl(urlsplit(animal039_attack_url).query))
        assert animal039_attack_query["fw"] == "240"
        assert animal039_attack_query["fh"] == "180"
        assert animal039_attack_query["cols"] == "10"
        assert animal039_attack_query["rows"] == "8"
        assert 0 <= int(animal039_attack_query["d"]) < 8
        assert 0 <= int(animal039_attack_query["f"]) < 10
        animal039_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal039_attack_url),
        )
        assert animal039_attack_sheet["status"] == 200, animal039_attack_sheet
        assert animal039_attack_sheet["content_type"] == "image/png", (
            animal039_attack_sheet
        )
        assert animal039_attack_sheet["cache_control"] == "no-cache", (
            animal039_attack_sheet
        )
        assert (
            animal039_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal039-attack-v2"][1]
        ), animal039_attack_sheet
        report["animal039_attack_sheet"] = animal039_attack_sheet

        # Arrange: detach the starter pet before replacing the combat fixture
        # with the same canonical 狂牛 at one HP. This prevents a queued pet
        # strike from racing the player's authoritative lethal action.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal039_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL039_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL039_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal039-stand-v2") + "?")
            + ");})()"
        )
        arranged_animal039_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal039_death_arranged"] = arranged_animal039_death

        # Assert: before the ordinary lethal action, the real one-HP consumer
        # naturally stands on the audited V2 atlas with its source geometry.
        animal039_stand_url = arranged_animal039_death["target"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal039_stand_url
        animal039_stand_query = dict(parse_qsl(urlsplit(animal039_stand_url).query))
        assert animal039_stand_query["fw"] == "240"
        assert animal039_stand_query["fh"] == "180"
        assert animal039_stand_query["cols"] == "10"
        assert animal039_stand_query["rows"] == "8"
        assert 0 <= int(animal039_stand_query["d"]) < 8
        assert 0 <= int(animal039_stand_query["f"]) < 10
        animal039_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal039_stand_url),
        )
        assert animal039_stand_sheet["status"] == 200, animal039_stand_sheet
        assert animal039_stand_sheet["content_type"] == "image/png", (
            animal039_stand_sheet
        )
        assert animal039_stand_sheet["cache_control"] == "no-cache", (
            animal039_stand_sheet
        )
        assert (
            animal039_stand_sheet["sha256"] == EXPECTED_ASSETS["animal039-stand-v2"][1]
        ), animal039_stand_sheet
        report["animal039_stand_consumer"] = arranged_animal039_death["target"]
        report["animal039_stand_sheet"] = animal039_stand_sheet

        # Act: kill the real one-HP source consumer through the ordinary
        # FlatBuffers player basic-attack path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal039_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal039_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal039_death_action"]["result"] == "killed", report[
            "animal039_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL039_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/天目山/狂牛.chr'"
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal039-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse addresses one of the exact 80
        # source frames and the mutable endpoint serves the installed V2 atlas.
        report["animal039_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal039_death_url = report["animal039_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal039_death_url
        animal039_death_query = dict(parse_qsl(urlsplit(animal039_death_url).query))
        assert animal039_death_query["fw"] == "240"
        assert animal039_death_query["fh"] == "180"
        assert animal039_death_query["cols"] == "10"
        assert animal039_death_query["rows"] == "8"
        assert 0 <= int(animal039_death_query["d"]) < 8
        assert 0 <= int(animal039_death_query["f"]) < 10
        animal039_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal039_death_url),
        )
        assert animal039_death_sheet["status"] == 200, animal039_death_sheet
        assert animal039_death_sheet["content_type"] == "image/png", (
            animal039_death_sheet
        )
        assert animal039_death_sheet["cache_control"] == "no-cache", (
            animal039_death_sheet
        )
        assert (
            animal039_death_sheet["sha256"] == EXPECTED_ASSETS["animal039-death-v2"][1]
        ), animal039_death_sheet
        report["animal039_death_sheet"] = animal039_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal039_death"] = True

        # Arrange: ask the server to create the canonical 杭州城蓝蝴蝶 actor.
        # The ordinary preview route owns its standing action, direction, frame,
        # position and sprite URL; the browser only selects the real template.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + ANIMAL040_TEMPLATE)
            + ");true"
        )

        # Act: observe the naturally standing authoritative 蓝蝴蝶 projection.
        report["animal040_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL040_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/蓝蝴蝶.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal040-stand-v2") + "?")
            + ")",
        )

        # Assert: runtime geometry and exact no-cache bytes match the complete
        # audited standing atlas without forcing an action, direction or frame.
        animal040_stand_url = report["animal040_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal040_stand_url
        animal040_stand_query = dict(parse_qsl(urlsplit(animal040_stand_url).query))
        assert animal040_stand_query["fw"] == "320"
        assert animal040_stand_query["fh"] == "240"
        assert animal040_stand_query["cols"] == "10"
        assert animal040_stand_query["rows"] == "8"
        assert 0 <= int(animal040_stand_query["d"]) < 8
        assert 0 <= int(animal040_stand_query["f"]) < 10
        animal040_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal040_stand_url),
        )
        assert animal040_stand_sheet["status"] == 200, animal040_stand_sheet
        assert animal040_stand_sheet["content_type"] == "image/png", (
            animal040_stand_sheet
        )
        assert animal040_stand_sheet["cache_control"] == "no-cache", (
            animal040_stand_sheet
        )
        assert (
            animal040_stand_sheet["sha256"] == EXPECTED_ASSETS["animal040-stand-v2"][1]
        ), animal040_stand_sheet
        report["animal040_stand_sheet"] = animal040_stand_sheet

        # Arrange: return the player to a neutral state, then ask the server to
        # create the canonical 杭州城蓝蝴蝶 combat fixture. The browser does not
        # assign the actor action, direction, frame, position, or sprite URL.
        animal040_fixture_ground = click_clear_ground(browser)
        report["animal040_fixture_click"] = animal040_fixture_ground["viewport"]
        report["animal040_fixture_ground"] = animal040_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL040_TEMPLATE)
            + ");true"
        )

        # Act: first observe the server-owned 蓝蝴蝶 closing range through its
        # canonical running action. The browser does not choose its movement,
        # direction, frame, position, or sprite URL.
        report["animal040_run_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL040_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/蓝蝴蝶.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='跑步'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal040-run-v2") + "?")
            + ")",
        )

        # Assert: the natural running request addresses one of the exact 40
        # source frames and the mutable endpoint serves the installed V2 atlas.
        animal040_run_url = report["animal040_run_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal040_run_url
        animal040_run_query = dict(parse_qsl(urlsplit(animal040_run_url).query))
        assert animal040_run_query["fw"] == "320"
        assert animal040_run_query["fh"] == "240"
        assert animal040_run_query["cols"] == "5"
        assert animal040_run_query["rows"] == "8"
        assert 0 <= int(animal040_run_query["d"]) < 8
        assert 0 <= int(animal040_run_query["f"]) < 5
        animal040_run_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal040_run_url),
        )
        assert animal040_run_sheet["status"] == 200, animal040_run_sheet
        assert animal040_run_sheet["content_type"] == "image/png", animal040_run_sheet
        assert animal040_run_sheet["cache_control"] == "no-cache", animal040_run_sheet
        assert (
            animal040_run_sheet["sha256"] == EXPECTED_ASSETS["animal040-run-v2"][1]
        ), animal040_run_sheet
        report["animal040_run_sheet"] = animal040_run_sheet

        # Act: observe the server-owned 蓝蝴蝶 entering its natural attack state.
        report["animal040_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL040_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/蓝蝴蝶.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal040-attack-v2") + "?")
            + ")",
        )

        # Assert: geometry and no-cache bytes match the complete audited V2 atlas.
        animal040_attack_url = report["animal040_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal040_attack_url
        animal040_attack_query = dict(parse_qsl(urlsplit(animal040_attack_url).query))
        assert animal040_attack_query["fw"] == "320"
        assert animal040_attack_query["fh"] == "240"
        assert animal040_attack_query["cols"] == "10"
        assert animal040_attack_query["rows"] == "8"
        assert 0 <= int(animal040_attack_query["d"]) < 8
        assert 0 <= int(animal040_attack_query["f"]) < 10
        animal040_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal040_attack_url),
        )
        assert animal040_attack_sheet["status"] == 200, animal040_attack_sheet
        assert animal040_attack_sheet["content_type"] == "image/png", (
            animal040_attack_sheet
        )
        assert animal040_attack_sheet["cache_control"] == "no-cache", (
            animal040_attack_sheet
        )
        assert (
            animal040_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal040-attack-v2"][1]
        ), animal040_attack_sheet
        report["animal040_attack_sheet"] = animal040_attack_sheet

        # Arrange: spawn the canonical 杭州城红蝴蝶. The ordinary preview route
        # owns its standing action, direction, frame, and sprite URL.
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewactor " + ANIMAL041_TEMPLATE)
            + ");true"
        )

        # Act: observe the naturally standing authoritative actor, without
        # assigning an action or frame in the browser.
        report["animal041_stand_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(ANIMAL041_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/红蝴蝶.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='站立'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal041-stand-v2") + "?")
            + ")",
        )

        # Assert: the server-selected source frame and exact mutable atlas
        # bytes match the installed complete V2 standing sheet.
        animal041_stand_url = report["animal041_stand_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal041_stand_url
        animal041_stand_query = dict(parse_qsl(urlsplit(animal041_stand_url).query))
        assert animal041_stand_query["fw"] == "320"
        assert animal041_stand_query["fh"] == "240"
        assert animal041_stand_query["cols"] == "10"
        assert animal041_stand_query["rows"] == "8"
        assert 0 <= int(animal041_stand_query["d"]) < 8
        assert 0 <= int(animal041_stand_query["f"]) < 10
        animal041_stand_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal041_stand_url),
        )
        assert animal041_stand_sheet["status"] == 200, animal041_stand_sheet
        assert animal041_stand_sheet["content_type"] == "image/png", (
            animal041_stand_sheet
        )
        assert animal041_stand_sheet["cache_control"] == "no-cache", (
            animal041_stand_sheet
        )
        assert (
            animal041_stand_sheet["sha256"] == EXPECTED_ASSETS["animal041-stand-v2"][1]
        ), animal041_stand_sheet
        report["animal041_stand_sheet"] = animal041_stand_sheet

        # Arrange: detach the starter pet before replacing the prior combat
        # fixture with a one-HP canonical 杭州城红蝴蝶. The fixture controls
        # setup only; the lethal transition remains the ordinary authoritative
        # player basic-attack route.
        pet_transfer = unequip_starter_pet(browser, owner)
        pet_restored = False
        report["pet_detached_for_animal041_death"] = {
            "name": pet_transfer["item"]["name"],
            "definition_id": pet_transfer["item"]["definition_id"],
            "bag_slot": pet_transfer["bag_slot"],
        }
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewreward " + ANIMAL041_TEMPLATE)
            + ");true"
        )
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL041_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/红蝴蝶.chr'"
            + "&&t.source_hp===1&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='站立';})()"
        )
        arranged_animal041_death = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "last_action_seq:r.last_action_seq,target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")};})()"
        )
        report["animal041_death_arranged"] = arranged_animal041_death

        # Act: kill the real one-HP source consumer through the ordinary
        # FlatBuffers player basic-attack path.
        browser.ev(
            "window.xlqy_cmd(" + json.dumps("attacknow " + NPC001_TARGET_ID) + ");true"
        )
        browser.wait(
            "(()=>{const r=JSON.parse(window.xlqy_render());return r.last_action_seq>"
            + str(arranged_animal041_death["last_action_seq"])
            + "&&r.last_action?.kind==='basic_attack'"
            + "&&r.last_action?.target_id==="
            + json.dumps(NPC001_TARGET_ID)
            + "&&r.last_action?.result!=='accepted';})()"
        )
        report["animal041_death_action"] = browser.ev(
            "JSON.parse(window.xlqy_render()).last_action"
        )
        assert report["animal041_death_action"]["result"] == "killed", report[
            "animal041_death_action"
        ]
        browser.wait(
            "(()=>{const t=JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ");return t?.name==="
            + json.dumps(ANIMAL041_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/杭州城/红蝴蝶.chr'"
            + "&&t.source_hp===0&&t.has_sprite===true"
            + "&&t.rendered_as==='sprite'&&t.render_intent?.action==='死亡'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("animal041-death-v2") + "?")
            + ");})()"
        )

        # Assert: the naturally projected corpse addresses one of the exact 80
        # source frames and the mutable endpoint serves the installed V2 atlas.
        report["animal041_death_consumer"] = browser.ev(
            "JSON.parse(window.xlqy_render()).entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")"
        )
        animal041_death_url = report["animal041_death_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in animal041_death_url
        animal041_death_query = dict(parse_qsl(urlsplit(animal041_death_url).query))
        assert animal041_death_query["fw"] == "320"
        assert animal041_death_query["fh"] == "240"
        assert animal041_death_query["cols"] == "10"
        assert animal041_death_query["rows"] == "8"
        assert 0 <= int(animal041_death_query["d"]) < 8
        assert 0 <= int(animal041_death_query["f"]) < 10
        animal041_death_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal041_death_url),
        )
        assert animal041_death_sheet["status"] == 200, animal041_death_sheet
        assert animal041_death_sheet["content_type"] == "image/png", (
            animal041_death_sheet
        )
        assert animal041_death_sheet["cache_control"] == "no-cache", (
            animal041_death_sheet
        )
        assert (
            animal041_death_sheet["sha256"] == EXPECTED_ASSETS["animal041-death-v2"][1]
        ), animal041_death_sheet
        report["animal041_death_sheet"] = animal041_death_sheet

        restore_starter_pet(browser, owner, pet_transfer)
        pet_restored = True
        report["pet_restored_after_animal041_death"] = True

        # Arrange: give the real server-owned pet and the canonical 洞庭湖底
        # 龙虾妖 room to engage. The fixture selects a source template only;
        # neither the browser nor this harness assigns action, angle or frame.
        animal042_fixture_ground = click_clear_ground(browser)
        report["animal042_fixture_ground"] = animal042_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + ANIMAL042_TEMPLATE)
            + ");true"
        )

        # Act: capture the first naturally projected, authoritative attack.
        # A missing actor, missing sprite, or non-attack state times out closed.
        report["animal042_attack_consumer"] = wait_for_entity_snapshot(
            browser, animal042_attack_condition()
        )
        report["animal042_attack_visible_frame"] = animal042_visible_frame(
            report["animal042_attack_consumer"]
        )
        assert report["animal042_attack_visible_frame"]["center_in_viewport"], report[
            "animal042_attack_visible_frame"
        ]
        assert report["animal042_attack_visible_frame"]["frame_intersects_viewport"], (
            report["animal042_attack_visible_frame"]
        )

        # Assert: the selected real source frame addresses this exact V2 atlas,
        # and the dynamic actor sheet serves the installed full-sheet bytes.
        animal042_attack_url = report["animal042_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        drawn_frame_url = report["animal042_attack_consumer"]["frame_url"]
        if not drawn_frame_url.startswith(("http://", "https://")):
            drawn_frame_url = "http://" + drawn_frame_url
        drawn_frame_parts = urlsplit(drawn_frame_url)
        requested_frame_parts = urlsplit(animal042_attack_url)
        assert drawn_frame_parts.path == requested_frame_parts.path
        loaded_texture_url = report["animal042_attack_consumer"]["texture_url"]
        if not loaded_texture_url.startswith(("http://", "https://")):
            loaded_texture_url = "http://" + loaded_texture_url
        loaded_texture_parts = urlsplit(loaded_texture_url)
        assert loaded_texture_parts.path == (
            "/sheet/" + expected_sheet_id("animal042-attack-v2")
        ), loaded_texture_url
        assert dict(parse_qsl(loaded_texture_parts.query))["asset-revision"] == "3"
        assert "asset-revision=3" in animal042_attack_url
        animal042_attack_query = dict(parse_qsl(urlsplit(animal042_attack_url).query))
        drawn_frame_query = dict(parse_qsl(drawn_frame_parts.query))
        for key in ("asset-revision", "d", "f", "fw", "fh", "cols", "rows", "a"):
            assert drawn_frame_query[key] == animal042_attack_query[key], (
                drawn_frame_url,
                animal042_attack_url,
            )
        assert animal042_attack_query["fw"] == "320"
        assert animal042_attack_query["fh"] == "240"
        assert animal042_attack_query["cols"] == "10"
        assert animal042_attack_query["rows"] == "8"
        assert 0 <= int(animal042_attack_query["d"]) < 8
        assert 0 <= int(animal042_attack_query["f"]) < 10
        animal042_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(animal042_attack_url),
        )
        assert animal042_attack_sheet["status"] == 200, animal042_attack_sheet
        assert animal042_attack_sheet["content_type"] == "image/png", (
            animal042_attack_sheet
        )
        assert animal042_attack_sheet["cache_control"] == "no-cache", (
            animal042_attack_sheet
        )
        assert (
            animal042_attack_sheet["sha256"]
            == EXPECTED_ASSETS["animal042-attack-v2"][1]
        ), animal042_attack_sheet
        report["animal042_attack_sheet"] = animal042_attack_sheet

        # The scene gate must see an actually loaded actor, not merely a
        # matching URL in an unrendered projection. The static atlas is also
        # checked by the EXPECTED_ASSETS loop below against this exact hash.
        browser.ready(expect_enemy=True)
        report["animal042_render"] = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {"
            "actor_count:r.actor_count,actors:r.actor_sprites,"
            "target:r.entities.find(e=>e.id==="
            + json.dumps(NPC001_TARGET_ID)
            + ")??null};})()"
        )
        animal042_render = report["animal042_render"]
        assert animal042_render["actor_count"] > 0, animal042_render
        assert (
            animal042_render["actors"]["loaded"] == animal042_render["actor_count"]
        ), animal042_render
        assert animal042_render["actors"]["failed"] == 0, animal042_render
        assert animal042_render["target"] is not None, animal042_render
        assert animal042_render["target"]["name"] == ANIMAL042_NAME, animal042_render
        assert animal042_render["target"]["has_sprite"] is True, animal042_render
        assert animal042_render["target"]["rendered_as"] == "sprite", animal042_render

        # Arrange: clear any selected actor and restore a neutral player state,
        # then create the canonical 武夷山秘道暗灵恶骨 combat fixture. The
        # browser does not assign the actor action, direction, frame, or URL.
        monster004_fixture_ground = click_clear_ground(browser)
        report["monster004_fixture_click"] = monster004_fixture_ground["viewport"]
        report["monster004_fixture_ground"] = monster004_fixture_ground
        browser.wait(
            "(()=>{const p=JSON.parse(window.xlqy_render()).player;"
            "return p.action==='站立'&&p.moving===false;})()"
        )
        browser.ev(
            "window.xlqy_cmd("
            + json.dumps("previewpetcombat " + MONSTER004_TEMPLATE)
            + ");true"
        )

        # Act: observe the server-owned 暗灵恶骨 entering its natural attack state.
        report["monster004_attack_consumer"] = wait_for_entity_snapshot(
            browser,
            "t?.name==="
            + json.dumps(MONSTER004_NAME)
            + "&&t.chr_file?.toLowerCase()==='/char/地图/华东/武夷山秘道/暗灵恶骨.chr'"
            + "&&t.has_sprite===true&&t.rendered_as==='sprite'&&t.source_hp>0"
            + "&&t.render_intent?.action==='攻击'"
            + "&&t.render_intent.requested_url.includes("
            + json.dumps("/sprite/" + expected_sheet_id("monster004-attack-v2") + "?")
            + ")",
        )

        # Assert: geometry and no-cache bytes must match the audited V2 atlas.
        monster004_attack_url = report["monster004_attack_consumer"]["render_intent"][
            "requested_url"
        ]
        assert "asset-revision=3" in monster004_attack_url
        monster004_attack_query = dict(parse_qsl(urlsplit(monster004_attack_url).query))
        assert monster004_attack_query["fw"] == "320"
        assert monster004_attack_query["fh"] == "240"
        assert monster004_attack_query["cols"] == "10"
        assert monster004_attack_query["rows"] == "8"
        assert 0 <= int(monster004_attack_query["d"]) < 8
        assert 0 <= int(monster004_attack_query["f"]) < 10
        monster004_attack_sheet = fetch_hash(
            browser,
            actor_sheet_url(monster004_attack_url),
        )
        assert monster004_attack_sheet["status"] == 200, monster004_attack_sheet
        assert monster004_attack_sheet["content_type"] == "image/png", (
            monster004_attack_sheet
        )
        assert monster004_attack_sheet["cache_control"] == "no-cache", (
            monster004_attack_sheet
        )
        assert (
            monster004_attack_sheet["sha256"]
            == EXPECTED_ASSETS["monster004-attack-v2"][1]
        ), monster004_attack_sheet
        report["monster004_attack_sheet"] = monster004_attack_sheet

        browser.pw("press", "s")
        browser.wait("JSON.parse(window.xlqy_render()).window.skill!==null")
        browser.click("skills.tab.2")
        browser.wait("JSON.parse(window.xlqy_render()).window.skill.page===2")
        browser.wait(
            "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
            + json.dumps("skills.icon." + WISDOM_SKILL)
            + ");return n?.visible;})()"
        )
        report["wisdom_node"] = browser.ev(
            "JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="
            + json.dumps("skills.icon." + WISDOM_SKILL)
            + ")"
        )
        assert report["wisdom_node"]["components"]["image_asset_state"] == "Loaded", (
            report["wisdom_node"]
        )
        expected_wisdom = EXPECTED_ASSETS["wisdom-v2"][0]
        assert report["wisdom_node"]["components"]["image_path"].endswith(
            "/assets/" + expected_wisdom
        ), report["wisdom_node"]

        for label, (relative, expected_hash) in EXPECTED_ASSETS.items():
            observation = fetch_hash(
                browser, args.asset_base.rstrip("/") + "/assets/" + relative
            )
            assert observation["status"] == 200, observation
            assert observation["content_type"] == "image/png", observation
            assert observation["sha256"] == expected_hash, observation
            report["assets"][label] = observation

        report["render"] = browser.ev(
            "(()=>{const r=JSON.parse(window.xlqy_render());return {player:r.player,map:r.map,actors:r.actor_sprites};})()"
        )
        assert report["render"]["player"]["sprite_drawn"], report["render"]
        assert report["render"]["map"]["ready"], report["render"]
        assert report["render"]["actors"]["failed"] == 0, report["render"]
        browser.pw(
            "screenshot", "--filename", str(args.out.with_suffix(".png").resolve())
        )
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=str(error))
        try:
            report["failure_session"] = browser.ev(
                "JSON.parse(window.xlqy_session_state())"
            )
            report["failure_render"] = browser.ev(
                "(()=>{const r=JSON.parse(window.xlqy_render());return {window:r.window.skill,"
                "ui_state:JSON.parse(window.xlqy_ui_state()),"
                "nodes:r.ui_trace.nodes.filter(n=>n.id.startsWith('skills.icon.')"
                "||n.id.startsWith('dialogue')||n.id.startsWith('inventory.')"
                "||n.id.startsWith('window.Inventory.')"
                "||n.id==='hud.action.inventory'),"
                "inventory_cursor:r.inventory_state?.cursor??null,"
                "player:r.player,map:r.map,actors:r.actor_sprites,last_action:r.last_action,"
                "combat_entities:r.entities.filter(e=>e.id==="
                + json.dumps(NPC001_TARGET_ID)
                + "||e.kind==='pet'||e.kind==='summon'),"
                "target:r.entities.find(e=>e.id==="
                + json.dumps(NPC001_TARGET_ID)
                + ")??null};})()"
            )
            report["failure_resources"] = browser.ev(
                "(()=>performance.getEntriesByType('resource').map(e=>({"
                "name:e.name,initiator_type:e.initiatorType,response_status:e.responseStatus??null,"
                "duration:e.duration,transfer_size:e.transferSize,"
                "encoded_body_size:e.encodedBodySize,decoded_body_size:e.decodedBodySize"
                "})).filter(e=>e.name.includes('/assets/maps/')||e.name.includes('/map/'))"
                ".slice(-500))()"
            )
            browser.pw(
                "screenshot",
                "--filename",
                str(args.out.with_suffix(".failed.png").resolve()),
            )
        except Exception as diagnostic_error:  # noqa: BLE001 - preserve primary failure
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if owner is not None and pet_transfer is not None and not pet_restored:
            try:
                restore_starter_pet(browser, owner, pet_transfer)
                report["pet_restored"] = True
            except Exception as cleanup_error:  # noqa: BLE001 - preserve primary failure
                report["pet_restore_error"] = repr(cleanup_error)
        args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        try:
            browser.pw("close")
        except subprocess.CalledProcessError:
            pass
        print(
            json.dumps(
                {"status": report["status"], "asset_count": len(report["assets"])}
            )
        )


if __name__ == "__main__":
    main()
