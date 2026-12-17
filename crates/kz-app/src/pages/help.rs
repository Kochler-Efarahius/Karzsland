//! 分析页和设置页共用旧工作台的两份说明。
use crate::style;
const GUIDE: &[&str] = &[
"先想清楚，再动参数。",
"数学模型可以分析：我想要的这张（组）牌，\n1、最快第几回合能到手？\n2、上手稳定性怎么样？",
"默认无过牌\n存在过牌时，回合则表示目标牌在卡组中的次序",
"基础操作方式：",
"1、导入：导入具体卡组后，点击目标牌，会相应地出现在第 2 节里，y 表示其在卡组内的张数（自动带出，不用填）。",
"2、调度：调整参数 c。c 是「调度时我打算留几张」。调度上限是稀有度约定的，不是工具有问题。",
"3、读数：调整参数 t。t 是你关心的那个回合——比如想在第 4 回合启动，就填 4。所有「达标率」都指「到 t* 回合为止拿到手」的概率。",
"进阶操作方式：",
"1、调度策略三选一。「新」按填的 c 留牌；「旧」见目标就全留；「不调度」当对比组。第 5 节的表格会把三种摆在一起算。",
"2、过牌：k 和 b 默认 1/0（每回合摸 1 张，不额外摸）。如果你卡组有过牌引擎，把 k 调大试；b 是「调度后额外摸几张」。",
"3、检索：t_s 填检索时对应回合。",
"4、多路线：「任一一条凑齐就算」——比如两套展开路线，哪条先来算哪条。",
"图表：竖线永远是 t*，竖线旁边标的数字就是此时的读数",
"关页面前会自动保存这套卡组的参数",
];
const EXPLANATION: &[&str] = &[
"数据分析的数是怎么算的",
"全部指标来自 03_系统/计算公式/变量说明.md 与 公式速查.md（你的公式原文），引擎按它逐条实现。这里只讲口径，不重复推导：",
"1、达标概率 S_t：从起手（先手 4 张 / 后手 5 张）开始，按调度策略留牌，之后每回合按 k 张摸牌，累计「手里已有每类目标 ≥ c_i」的概率。摸完整个卡组必然达标，所以曲线最后到 100%。",
"2、E[D] 期望回合：对 f_t（恰好在第 t 回合达标）加权平均，外加没达标部分的截断补偿。",
"3、t_q / CTE：分位回合与条件尾部期望，q 默认 0.9。",
"4、η、C_b：抽牌效率与过滤成本，分「净摸牌」和「物理手牌」两种口径，后者计入手牌里目标牌的沉没数量 E[d]。",
"5、β_i 瓶颈：把某类目标的 c_i 加 1 后期望回合变慢多少，占总变慢的比例。",
"6、多路线 F36：每条路线各自定 c，任一条凑齐即算达标，容斥并集。",
"两条会自动改你输入的规则：目标总张数 Y 超过 M 时，M 按 Y 抬升；窗口 t1 > t2 时自动交换。c_i 超过 y_i 时按公式截到 y_i 并提示。",
];

pub(super) fn guides(ui: &mut egui::Ui, open: &mut [bool]) {
    let docs = [("怎么调参数", GUIDE), ("数据分析说明", EXPLANATION)];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        for ((label, _), show) in docs.iter().zip(open.iter_mut()) {
            let action = if *show { "收起" } else { "展开" };
            let button = egui::Button::new(
                egui::RichText::new(format!("{label} · {action}"))
                    .font(style::label())
                    .color(style::INK),
            )
            .frame(false)
            .corner_radius(0.);
            if ui.add(button).clicked() {
                *show = !*show;
            }
        }
    });
    for ((_, lines), show) in docs.iter().zip(open.iter()) {
        if *show {
            ui.add_space(8.);
            for &line in *lines {
                ui.label(
                    egui::RichText::new(line)
                        .font(style::label())
                        .color(style::DIM),
                );
                ui.add_space(4.);
            }
        }
    }
}
