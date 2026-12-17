# 商店改动配置：`data/items/shop_changes.json`

原版有 35 个普通商店（收仙币）和 11 个藏珍阁页面（收元宝）。`data/items/shops.json`
是它们的逐字导出，不要改。重制版对商店的所有改动都写在
`data/items/shop_changes.json` 里，代码里没有别的上架或下架。

服务器启动时读一次这个文件。改完要重启服务器才生效。客户端的货架、价格和文字都由服务器发送，
所以只改这个文件不需要发新客户端。

## 能写什么

每一条都要写 `reason`（谁在哪天定的、为什么）。

| 键 | 作用 | 例子 |
|---|---|---|
| `never_sell` | 永不出售的物品 | 强化宝石、洗练石、神器碎片 |
| `removed` | 从一个商店下架；`cash/藏珍阁/*` 表示藏珍阁每一页 | 声望丹 |
| `removed_pages` | 去掉藏珍阁的一整页，菜单里那一行也跟着去掉 | `cash/藏珍阁/钥匙` |
| `added` | 加卖：商店、物品、价格、货币 | 转职丹，10000 元宝 |
| `prices` | 改价：物品、货币、现价 `original`、新价 `price`，所有卖它的商店一起改 | 目前没有 |
| `replaced` | 用另一件物品顶替一件藏珍阁商品，位置和价格不变 | 宠物忠诚卷轴 → 宠物自动复活卷轴 |
| `cash_goods_are_bound` | 藏珍阁商品到手是否认主；`false` 时按原版每件物品自己的标记 | `true` |

例子：

```json
"added": [
  {"shop": "cash/藏珍阁/其他", "item": "转职丹", "price": 10000, "currency": "元宝",
   "reason": "原版有价格但没有货架"}
],
"prices": [
  {"item": "修理符", "currency": "仙币", "original": 10, "price": 20,
   "reason": "例子"}
]
```

商店的写法是 `normal/<城>/<店>` 或 `cash/藏珍阁/<页>`，和 `shops.json` 的 `id` 相同。

没有每天限购或每次限购，原版没有，重制版也没有加。单次最多买 10,000 个（一组）是叠放上限，不是商店规则。

## 服务器什么时候拒绝启动

- `never_sell` 里的物品在任何商店里出现，不管它来自 `shops.json` 还是 `added`。错误会写明物品和商店，例如：
  `强化宝石 is on the never_sell list of items/shop_changes.json, but shop normal/杭州城/符纸 sells it`
- 有不认识的字段、物品或商店，或者缺少原因
- 下架一件本来就不卖的东西；从藏珍阁的一页下架，别的页还在卖
- 加卖一件那里已经在卖的东西，货币不对，或同一物品两个商店两种价格
- `original` 和现在的价格不同
- 仙币价格低于基础价的一半：商店按基础价的一半回收，更低就能来回买卖赚钱

## 怎么改

1. 改 `data/items/shop_changes.json`。
2. 在 `server/` 里运行测试。`every_shelf_sells_exactly_the_recorded_goods` 会失败，并列出货架的变化。
3. 变化正是想要的，就更新记录，把两个文件一起提交：

   ```bash
   XLQY_SHELVES_BLESS=1 cargo test --release -p xlqy3-server --lib effective_shelves
   ```

`server/crates/server/src/shop/effective_shelves.tsv` 记录每个商店最后卖什么、多少钱、放在哪一格，
所以评审时看它的改动就知道玩家会看到什么。

格子由服务器排：原来没有空格的页面，下架后后面的商品往前补，新商品放在最后；
原来有空格的页面（例如杂货）其余商品不动。

## 这个文件管不到的地方

- **仙侣使者、多宝道人、藏仙、试炼仙子、寿星**不是商店，是原版任务脚本（`data/tasks/task_ir.json`）。
  多宝道人按原版用仙币和元神换神器碎片，这不算商店出售，`never_sell` 不检查它。
- **物品的使用脚本。** 测试 `no_good_on_sale_gives_a_never_sell_item_when_used` 会查在卖的东西用了以后能不能得到
  `never_sell` 里的物品。现在只有「答题纸」：它的灯谜没有任何地方会开启，所以拿不到；以后要开灯谜活动，先处理它。
- **玩家摆摊和交易。** 玩家之间可以照常买卖。
