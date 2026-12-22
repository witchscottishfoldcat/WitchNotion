"""Deterministic, normal UTF-8 Markdown. No separators or index hints for the app."""

from pathlib import Path
import sys


def paragraphs(n):
    city = [
        "苏州",
        "南京",
        "杭州",
        "武汉",
        "成都",
        "昆明",
        "广州",
        "泉州",
        "青岛",
        "北京",
    ][n % 10]
    subject = [
        "河边的柳树",
        "旧城的石桥",
        "清晨的茶馆",
        "书店的橱窗",
        "站台的雨棚",
        "沿街的灯火",
        "巷口的白猫",
    ][n % 7]
    yield f"## 第 {n + 1} 站 · {city}的散步手记"
    yield f"清晨沿河堤往东走，经过{subject}。阳光从树叶间落下来，地面上出现了一片片浅绿色的光斑。"
    yield f"这一页记下 **{city}** 的声音和 *颜色*，把 ~~昨天的清单~~ 换成今天的安排。🌿"
    yield "- [x] 给相机充电\n- [ ] 带上速写本和热茶\n    - [ ] 备用铅笔"
    yield f"> {subject}，和照片里一样安静。"
    yield "| 路线 | 时长 | 计划 |\n| --- | --- | --- |\n| 老街 | 25 分钟 | 早餐 |\n| 河岸 | 40 分钟 | 写生 |"
    yield f'~~~rust\nlet city = "{city}";\n\n// 第 {n + 1} 次观察\nprintln!("{{city}}");\n~~~'
    yield f"阅读 [Markdown 语法](https://spec.commonmark.org/) · 记录编号 `walk-{n + 1:05}`。"
    yield "1. 从车站步行到旧书店\n2. 穿过花市，沿河岸回家"
    yield f"日落时整理第 {n + 1} 组照片，最喜欢的一张是{subject}。"


def generate(root, count):
    root.mkdir(exist_ok=True, parents=True)
    name = root / f"{count:05d} 块 · 城市手记.md"
    with name.open("wb") as f:
        for n in range(count // 10):
            for s in paragraphs(n):
                f.write((s + "\n\n").encode())
    print(name, name.stat().st_size)


if __name__ == "__main__":
    for count in (10000, 50000):
        generate(Path(sys.argv[1]), count)
