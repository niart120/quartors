# Quarto ルール仕様

- 文書状態: Version 2
- 規範対象: `quartors-core`
- 対象リリース: `quartors 0.2.0`

この文書は `quartors` が実装するゲーム規則を固定する。ルール解釈が他文書と衝突した場合、この文書を優先する。

## 1. 採用するルール

盤面は4×4、駒は16個とする。各駒は4個の二値属性を持ち、同じ駒は存在しない。

勝利条件は、横4列、縦4列、2本の主対角線のいずれかに置かれた4個の駒が、少なくとも1個の属性について全て同じ値を持つことである。2×2の正方形、勝利宣言、宣言忘れの指摘、駒数・盤面サイズを変える派生ルールは採用しない。勝利条件を満たした配置が行われた時点で自動的に終局する。

## 2. プレイヤーと複合手番

プレイヤーは `P0` と `P1` の2人である。

公開状態はSELECT/PLACEの中間phaseを持たない。初手だけ相手へ渡す駒を選び、以後は相手から渡された駒の配置と次に渡す駒の選択を1個のActionとして適用する。

```text
P0 GiveOnly(piece_a)
    -> P1 PlaceAndGive(position_a, piece_b)
    -> P0 PlaceAndGive(position_b, piece_c)
    -> ...
    -> Px PlaceOnly(winning_or_last_position)
    -> terminal
```

- 初期状態のactorは `first_selector` であり、既定値は `P0` である。
- 合法な非終局Actionの適用後は必ずactorを交代する。
- `PlaceOnly` は配置によって勝利または盤面満杯になる場合だけ合法であり、適用後は終局する。
- 終局状態にactorは存在しない。

## 3. 駒と位置の符号化

駒IDは `0..15` の整数とし、4ビットの各ビットが1個の属性を表す。

```text
piece_id = a0 | (a1 << 1) | (a2 << 2) | (a3 << 3)
```

盤面位置は `0..15` の行優先順とする。

```text
 0  1  2  3
 4  5  6  7
 8  9 10 11
12 13 14 15
```

```text
row = position / 4
col = position % 4
position = row * 4 + col
```

## 4. Action v2

Actionは次の3 variantだけを持つ。

```text
GiveOnly(piece)
PlaceOnly(position)
PlaceAndGive(position, give_piece)
```

配列上はplace軸とgive軸をそれぞれ17要素とし、index 16を「なし」に使う。

| Action | place軸 | give軸 |
|---|---:|---:|
| `PlaceAndGive` | position `0..15` | piece `0..15` |
| `PlaceOnly` | position `0..15` | none `16` |
| `GiveOnly` | none `16` | piece `0..15` |
| 不正 | none `16` | none `16` |

平坦なindexは `place * 17 + give` とする。したがってActionのindexは `0..287` のうち上表に対応する288個であり、index 288、すなわち `(16,16)` は常に不正である。

```text
ACTION_AXIS_SIZE = 17
ACTION_NONE_INDEX = 16
ACTION_SHAPE = (17, 17)
ACTION_SIZE = 289
ACTION_ENCODING_VERSION = 2
```

`ACTION_SIZE` は方策配列の要素数であり、有効なAction数ではない。

## 5. 合法手

### 5.1 初期状態

初期状態では16個の `GiveOnly(piece)` だけが合法である。適用時にpieceを残り駒集合から除き、配置待ち駒に設定し、actorを交代する。

### 5.2 配置待ち駒がある非終局状態

各空き位置へ配置待ち駒を仮配置し、結果によって合法Actionを決める。

- 仮配置が勝利または盤面満杯になる位置では、`PlaceOnly(position)` だけを合法とする。
- 仮配置後も続行する位置では、残り駒ごとの `PlaceAndGive(position, give_piece)` を合法とする。
- 続行する位置の `PlaceOnly` と、終局する位置の `PlaceAndGive` は不正である。

初手の `GiveOnly` 後は空き位置16、残り駒15なので最大分岐は240である。

`PlaceAndGive` は配置待ち駒を盤面へ置き、`give_piece` を残り駒集合から除いて次の配置待ち駒に設定し、actorを交代する。

`PlaceOnly` は配置待ち駒を盤面へ置き、勝敗または引き分けを確定する。give違いの終局Action別名は作らない。

### 5.3 終局状態

終局状態の合法手集合は空である。終局後のAction適用は不正操作とする。`(16,16)` は状態にかかわらず非合法である。

Rust内部の合法手集合は289ビットを保持できる5語の固定長bitsetとする。Pythonの正本は `(17,17)` の `State.action_mask()` であり、整数bit maskは公開しない。

## 6. 勝利判定

勝利判定対象の10列は次である。

```text
Rows:        [0,1,2,3] [4,5,6,7] [8,9,10,11] [12,13,14,15]
Columns:     [0,4,8,12] [1,5,9,13] [2,6,10,14] [3,7,11,15]
Diagonals:   [0,5,10,15] [3,6,9,12]
```

4個の駒IDを `p0, p1, p2, p3` としたとき、次のいずれかが非ゼロなら共通属性が存在する。

```text
all_one  = p0 & p1 & p2 & p3
all_zero = (~p0 & ~p1 & ~p2 & ~p3) & 0b1111
is_quarto = (all_one | all_zero) != 0
```

空きマスを含む列は勝利判定の対象外である。

## 7. 終局と結果

配置を含むActionでは次の順序で判定する。

1. 新しい盤面が勝利条件を満たす場合、配置したactorの勝利
2. 勝利条件を満たさず盤面が満杯の場合、引き分け
3. それ以外は `PlaceAndGive` の `give_piece` を次の配置待ち駒にしてactorを交代

結果は `P0_WIN`、`P1_WIN`、`DRAW`、または非終局の結果なしである。

| 結果 | P0 | P1 |
|---|---:|---:|
| P0勝利 | +1 | -1 |
| P1勝利 | -1 | +1 |
| 引き分け | 0 | 0 |
| 非終局 | 0 | 0 |

非終局の `(0, 0)` と引き分けは `is_terminal` または `outcome` で区別する。

## 8. plyと配置数

`ply` は複合Action数であり、1ゲームの最大値は17である。

- 初手 `GiveOnly`: 1回
- 駒を置くAction: 最大16回

`placement_count` は盤面上の駒数を表す。初期状態では `ply == placement_count == 0`、初手後は `ply == 1` かつ `placement_count == 0`、以後は `ply == placement_count + 1` である。

```text
MAX_PLIES = 17
```

## 9. 状態不変条件

有効な状態は全て次を満たす。

1. 盤面上の駒IDは重複しない。
2. 配置待ち駒は盤面上にも残り駒集合にも存在しない。
3. 盤面上の駒は残り駒集合に存在しない。
4. 盤面上の駒、配置待ち駒、残り駒集合は16駒を重複なく分割する。
5. `selected_piece is None` の非終局状態は `ply == 0` の初期状態だけである。
6. 初期状態以外の非終局状態には配置待ち駒が1個存在する。
7. `ply` は `0..17`、`placement_count` は `0..16` の範囲にある。
8. 初期状態以外では `ply == placement_count + 1` である。
9. 終局状態の合法手集合は空である。
10. 勝者が存在する場合、その勝者は最後に駒を配置したactorである。
11. 初期状態から合法Actionだけを適用した状態は常に上記を満たす。

公開APIは不変条件を破る状態を生成しない。テスト専用構築器を除き、任意の盤面配列から直接 `State` を構築するAPIは公開しない。

## 10. 盤面対称性

盤面対称性は正方形の8変換とする。

- 恒等変換
- 90度、180度、270度回転
- 水平反転、垂直反転
- 主対角線反転、副対角線反転

座標 `(r, c)` に対する変換は次で固定する。回転方向は時計回りである。

| 対称変換 | 変換後座標 |
|---|---|
| `IDENTITY` | `(r, c)` |
| `ROTATE_90` | `(c, 3-r)` |
| `ROTATE_180` | `(3-r, 3-c)` |
| `ROTATE_270` | `(3-c, r)` |
| `FLIP_HORIZONTAL` | `(3-r, c)` |
| `FLIP_VERTICAL` | `(r, 3-c)` |
| `FLIP_MAIN_DIAGONAL` | `(c, r)` |
| `FLIP_ANTI_DIAGONAL` | `(3-c, 3-r)` |

`transform_action(action, symmetry)` はActionのplace軸だけを変換する。`GiveOnly` は変化せず、`PlaceOnly` と `PlaceAndGive` はpositionだけを変換し、give pieceは変えない。駒属性のビット置換や0/1反転は対象外とする。
