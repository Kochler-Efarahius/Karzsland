# -*- coding: utf-8 -*-
"""ingest.py —— 把 index.json + data/transcripts/*.jsonl 落成 K数据库 下的单卡 .md。

用法:
    python ingest.py [--db <K数据库>] [--country 01德国]

转录记录 JSONL（每行一张卡）:
    {"id":"<文件名去扩展名>","kw":"闪击,烟幕","rules":["部署：移至前线。"],"status":"ok"}
    kw 为空串表示该卡没有关键词行；status 取 ok / suspect。
缺转录记录的卡写成「待转录」占位，validate.py 会报出来。
"""
import argparse, json, os, re
from paths import DATA, IMAGES, OFFICIAL

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(HERE, "data", "index.json")
TRANS = os.path.join(HERE, "data", "transcripts")
DEFAULT_DB = DATA
# 卡图库根目录（每张卡一个以卡名命名的文件夹）
LIB_ROOT = IMAGES
OFFICIAL_FIELDS = os.path.join(OFFICIAL, "card_fields.json")

TYPE_LABEL = {"步兵": "步兵单位", "坦克": "坦克单位", "火炮": "火炮单位",
              "战斗机": "战斗机单位", "轰炸机": "轰炸机单位"}
KEYWORD_CANON = {"情报1": "情报 1", "情报2": "情报 2", "情报3": "情报 3",
                 "重甲1": "重甲 1", "重甲2": "重甲 2", "重甲3": "重甲 3"}


def cost_dir(cost):
    if cost == 0:
        return "0费"
    if 1 <= cost <= 10:
        return "%d费" % cost
    return "11费以上"


def _add(rec, out):
    if isinstance(rec, dict) and rec.get("id"):
        out[rec["id"]] = rec


def load_transcripts():
    """扫描 data/transcripts 下所有 .json / .jsonl（可放在国家子目录里）。"""
    out = {}
    if not os.path.isdir(TRANS):
        return out
    all_paths = []
    for root, _dirs, files in os.walk(TRANS):
        for fn in files:
            all_paths.append(os.path.join(root, fn))
    # 加载顺序：普通记录 -> zz_fixups -> manual_recovered -> official_v54（官方核对最后覆盖）
    def _prio(p):
        if "official_v54" in p:
            return 3
        if "manual_recovered" in p:
            return 2
        if "zz_fixups" in p:
            return 1
        return 0
    all_paths.sort(key=lambda p: (_prio(p), p))
    for path in all_paths:
        if True:
            fn = os.path.basename(path)
            low = fn.lower()
            if low.endswith(".jsonl"):
                with open(path, encoding="utf-8") as f:
                    for line in f:
                        line = line.strip()
                        if not line:
                            continue
                        try:
                            _add(json.loads(line), out)
                        except json.JSONDecodeError:
                            pass
            elif low.endswith(".json"):
                try:
                    with open(path, encoding="utf-8") as f:
                        data = json.load(f)
                except json.JSONDecodeError:
                    continue
                if isinstance(data, dict) and "records" in data:
                    for rec in data["records"]:
                        _add(rec, out)
                elif isinstance(data, list):
                    for rec in data:
                        _add(rec, out)
                else:
                    _add(data, out)
    return out


def yaml_scalar(s):
    s = (s or "").replace("\n", " ").strip()
    if s == "":
        return '""'
    if re.search(r'[:#\[\]{}",]', s):
        return '"' + s.replace('"', '\\"') + '"'
    return s


def link_relations(db, id_to_path):
    """把正文“从属/衍生”里的官方ID替换成准确的路径双链。"""
    pat = re.compile(r"^- (从属|衍生)：(.+?)（官方ID: ([^；]+)；类型: ([^）]+)）$")
    for root, dirs, files in os.walk(db):
        dirs[:] = [d for d in dirs if d not in (".obsidian", "关键词", "系列", "类别", "DIY")]
        for fn in files:
            if not fn.endswith(".md") or fn.endswith("索引.md"):
                continue
            p = os.path.join(root, fn)
            with open(p, encoding="utf-8") as f:
                t = f.read()
            if "从属：" not in t and "衍生：" not in t:
                continue
            lines = []
            changed = False
            for line in t.splitlines():
                m = pat.match(line)
                if m:
                    label, name, oid, typ = m.group(1), m.group(2), m.group(3), m.group(4)
                    target = id_to_path.get(oid)
                    if target:
                        alias = target.rsplit("/", 1)[-1]
                        line = "- %s：[[%s|%s]]（类型: %s）" % (label, target, alias, typ)
                        changed = True
                lines.append(line)
            if changed:
                with open(p, "w", encoding="utf-8") as f:
                    f.write("\n".join(lines) + "\n")


def read_eval(path):
    """读取已有 md 的「卡牌评价」段，重跑时原样保留。"""
    if not os.path.exists(path):
        return ""
    with open(path, encoding="utf-8") as f:
        t = f.read()
    if "## 卡牌评价" not in t:
        return ""
    return t.split("## 卡牌评价", 1)[1].strip()


def yaml_code(s):
    return '"' + str(s or "").replace('"', '\\"') + '"'


def image_link(card, stem):
    """指向卡图库中原图的 Obsidian 双链（库根 = D:\桌面\卡兹陆\卡牌数据库）。

    路径取 index.json 里的实际位置，卡名文件夹与 md 名不一致时也不会断链。
    """
    d = card.get("dir") or (card["country"] + "/" + cost_dir(card["cost"]) + "/" + stem)
    return "[[02_卡牌图片库/%s/%s]]" % (d, card["file"])


def build_md(card, rec, stem="", official=None, eval_md=""):
    type_label = TYPE_LABEL.get(card["type"], card["type"])
    kw_raw = (rec.get("kw") or "").strip()
    rules = [r for r in (rec.get("rules") or []) if r.strip()]
    suspect = rec.get("status") == "suspect"
    official = official or {}
    kws = [k for k in re.split(r"[,，]\s*", kw_raw) if k] if kw_raw else []
    kws = [KEYWORD_CANON.get(k.strip(), k.strip()) for k in kws if k.strip()]
    kw = ",".join(kws)
    L = ["---"]
    L.append("卡名: " + yaml_scalar(card["name"]))
    L.append("国家: " + yaml_scalar(card["country"]))
    # 费用以 card_fields.json 的 cost 覆盖为准；只改字段值，卡图目录仍按文件名（见 parse.py）
    cost = official.get("cost") if official.get("cost") is not None else card["cost"]
    L.append("费用: %d" % cost)
    L.append("行动花费: " + (str(card["act"]) if card["is_unit"] else ""))
    # 稀有度以 card_fields.json 的 rarity 覆盖为准（卡图文件名不改名，见 parse.py）
    L.append("稀有度: " + yaml_scalar(official.get("rarity") or card["rarity"]))
    L.append("类型: " + yaml_scalar(type_label))
    L.append("系列: " + yaml_scalar(card["series"]))
    if kws:
        L.append("关键词: [" + ", ".join(yaml_scalar(k) for k in kws) + "]")
    else:
        L.append("关键词: []")
    for label, key in (("触发", "triggers"), ("效果", "effects"), ("目标", "targets")):
        vals = official.get(key) or []
        if vals:
            L.append(label + ": [" + ", ".join(yaml_scalar(x) for x in vals) + "]")
    if official.get("tagSource"):
        L.append("标签来源: " + yaml_scalar(official["tagSource"]))
    L.append("攻击: " + (str(card["atk"]) if card["is_unit"] else ""))
    L.append("防御: " + (str(card["def"]) if card["is_unit"] else ""))
    L.append("来源文件: " + yaml_scalar(card["file"]))
    L.append("转录: " + ("存疑" if suspect else ("已核对" if rec else "待转录")))
    if official:
        if official.get("officialId"):
            L.append("官方ID: " + yaml_scalar(official["officialId"]))
        if (official.get("officialName") and official["officialName"] != card["name"]
                and official.get("officialStatus") in ("已替换", "新建")):
            L.append("官方名: " + yaml_scalar(official["officialName"]))
        if official.get("importCode"):
            L.append("导入代码: " + yaml_code(official["importCode"]))
        if official.get("pool"):
            L.append("卡池: " + yaml_scalar(official["pool"]))
        if official.get("english"):
            L.append("英文名: " + yaml_scalar(official["english"]))
        if official.get("category"):
            L.append("卡牌类别: " + yaml_scalar(official["category"]))
        if official.get("variant"):
            L.append("变体: " + yaml_scalar(official["variant"]))
        if official.get("baseCard"):
            L.append("基础卡: " + yaml_scalar(official["baseCard"]))
        if "playable" in official:
            L.append("是否可构筑: " + ("是" if official["playable"] else "否"))
        if official.get("language"):
            L.append("语言: " + yaml_scalar(official["language"]))
        if official.get("version"):
            L.append("版本: " + yaml_scalar(official["version"]))
        if official.get("officialStatus"):
            L.append("官方对应: " + yaml_scalar(official["officialStatus"]))
        if official.get("aliases"):
            L.append("别名: [" + ", ".join(yaml_scalar(x) for x in official["aliases"]) + "]")
        if official.get("fromRelations"):
            L.append("从属关系: [" + ", ".join(yaml_scalar(x) for x in official["fromRelations"]) + "]")
        if official.get("toRelations"):
            L.append("衍生关系: [" + ", ".join(yaml_scalar(x) for x in official["toRelations"]) + "]")
        if official.get("relationSource"):
            L.append("关系来源: " + yaml_scalar(official["relationSource"]))
    if stem:
        L.append("图片: " + yaml_scalar(image_link(card, stem)))  # 形如 "[[原图.jpg]]"
    if card.get("note"):
        L.append("备注: " + yaml_scalar(card["note"]))
    L.append("---")
    L.append("")
    L.append("# " + card["name"])
    L.append("")
    if kw:
        L.append("**" + kw + "**")
        L.append("")
    if rules:
        L.extend(rules)
    elif not kw:
        # 卡面确实没有任何规则文字（白板单位）：记 "-"；尚未转录才写占位
        L.append("-" if rec else "[待转录]")
    if suspect and rec.get("note"):
        L.append("")
        L.append("> [存疑] " + rec["note"])
    # 从属与衍生关系（在评价之前）
    if official.get("fromRelations") or official.get("toRelations"):
        L.append("")
        L.append("## 从属与衍生")
        L.append("")
        for label, key in (("从属", "fromRelations"), ("衍生", "toRelations")):
            for item in official.get(key) or []:
                parts = str(item).split("|")
                name = parts[0] if parts else item
                oid = parts[1] if len(parts) > 1 else ""
                typ = parts[2] if len(parts) > 2 else ""
                L.append("- %s：%s（官方ID: %s；类型: %s）" % (label, name, oid, typ))
    # 卡牌评价：保留标题与已有内容（重跑不丢）
    L.append("")
    L.append("## 卡牌评价")
    if eval_md:
        L.append("")
        L.append(eval_md.rstrip())
    return "\n".join(L).rstrip() + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--db", default=DEFAULT_DB)
    ap.add_argument("--country", default="")
    a = ap.parse_args()

    with open(INDEX, encoding="utf-8") as f:
        idx = json.load(f)
    trans = load_transcripts()
    official = {}
    if os.path.exists(OFFICIAL_FIELDS):
        with open(OFFICIAL_FIELDS, encoding="utf-8") as f:
            official = json.load(f)
    cards = [c for c in idx["cards"] if not a.country or c["country"] == a.country]

    # 同国同费同名 -> 预统计，加（攻-防）或（编号尾）后缀
    bucket = {}
    for c in cards:
        bucket.setdefault((c["country"], cost_dir(c["cost"]), c["name"].strip()), []).append(c)

    done = missing = 0
    per_country = {}
    taken = set()
    out_map = {}  # card id -> 实际 md 文件名（索引页用）
    id_to_path = {}  # card id -> 正文双链目标
    for key, group in bucket.items():
        country, cdir, name = key
        d = os.path.join(a.db, country, cdir)
        os.makedirs(d, exist_ok=True)
        # 同组内按源文件名排序，保证每次生成的后缀顺序一致（避免 1-2 / 1-2-2 互换）
        for i, card in enumerate(sorted(group, key=lambda c: c["file"])):
            if len(group) == 1:
                fname = name + ".md"
            else:
                tag = ("%d-%d" % (card["atk"], card["def"])) if card["is_unit"] else card["series"]
                fname = "%s（%s）.md" % (name, tag)
                k = 2
                while (d, fname) in taken:
                    fname = "%s（%s-%d）.md" % (name, tag, k)
                    k += 1
            taken.add((d, fname))
            rec = trans.get(card["id"])
            if rec:
                done += 1
            else:
                missing += 1
            md_path = os.path.join(d, fname)
            eval_md = read_eval(md_path)
            with open(md_path, "w", encoding="utf-8") as f:
                f.write(build_md(card, rec or {}, fname[:-3], official.get(card["file"], {}), eval_md))
            out_map[card["id"]] = fname[:-3] if fname.endswith(".md") else fname
            id_to_path[card["id"]] = "01_卡牌数据库/%s/%s/%s" % (country, cdir, fname[:-3])
            oid = (official.get(card["file"]) or {}).get("officialId")
            if oid:
                id_to_path[oid] = "01_卡牌数据库/%s/%s/%s" % (country, cdir, fname[:-3])
            per_country[country] = per_country.get(country, 0) + 1

    link_relations(a.db, id_to_path)

    # 每个国家生成一张索引页，按费用分组
    for country in sorted(per_country):
        cc = [c for c in cards if c["country"] == country]
        groups = {}
        for c in cc:
            groups.setdefault(cost_dir(c["cost"]), []).append(c)
        L = ["---", "国家: " + yaml_scalar(country), "卡牌数: %d" % len(cc), "---", "",
             "# " + country + " 卡牌索引", ""]
        order = ["0费"] + ["%d费" % i for i in range(1, 11)] + ["11费以上"]
        for g in order:
            if g not in groups:
                continue
            L.append("## " + g + "（%d 张）" % len(groups[g]))
            L.append("")
            for c in sorted(groups[g], key=lambda x: x["name"]):
                tag = ""
                if c["is_unit"]:
                    tag = " · %d/%d" % (c["atk"], c["def"])
                stem = out_map.get(c["id"], c["name"].strip())
                link = "[[01_卡牌数据库/%s/%s/%s|%s]]" % (country, g, stem, stem)
                cat = official.get(c["file"], {}).get("category", "")
                cat_tag = "" if cat in ("", "官方") else " · " + cat
                rar = (official.get(c["file"]) or {}).get("rarity") or c["rarity"]
                L.append("- " + link + " · " + rar + " · " + TYPE_LABEL.get(c["type"], c["type"]) + cat_tag + tag)
            L.append("")
        idx_path = os.path.join(a.db, country, country + "索引.md")
        with open(idx_path, "w", encoding="utf-8") as f:
            f.write("\n".join(L).rstrip() + "\n")

    print("written", sum(per_country.values()), "transcribed", done, "missing", missing)
    for k in sorted(per_country):
        print(k, per_country[k])


if __name__ == "__main__":
    main()