//! 撤销 / 重做栈（T55 步骤 4）：对象数组整表快照（deck_edit T38 卡表快照同模式）。
//! 加 / 删 / 移动 / 改属性都先 `push` 改动前的整表；Ctrl+Z 弹一条回填，被顶下来的
//! 现值进 redo。上限 [`HISTORY_MAX`]（内存原则 #67）。

use kz_core::BoardObject;

/// 栈上限（deck_edit `HISTORY_MAX` 同值；快照 = 整对象表，白板对象更重——矩形 /
/// 笔迹都在百字节级，50 条上限内存可控）。
const HISTORY_MAX: usize = 50;

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Vec<BoardObject>>,
    redo: Vec<Vec<BoardObject>>,
}

impl History {
    /// 改动**前**压一条快照；新操作清空 redo（时间线分叉语义）。
    pub(crate) fn push(&mut self, snapshot: Vec<BoardObject>) {
        if self.undo.len() >= HISTORY_MAX {
            self.undo.remove(0);
        }
        self.undo.push(snapshot);
        self.redo.clear();
    }

    /// 撤一步：弹出快照回填 `current`，返回 true = 有动作（false = 空栈不动）。
    /// 被替换下来的现值进 redo。
    pub(crate) fn undo(&mut self, current: &mut Vec<BoardObject>) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        if self.redo.len() >= HISTORY_MAX {
            self.redo.remove(0);
        }
        self.redo.push(std::mem::replace(current, prev));
        true
    }

    /// 重做一步：弹出 redo 快照回填，现值回到 undo（与 undo 对称）。
    pub(crate) fn redo(&mut self, current: &mut Vec<BoardObject>) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        if self.undo.len() >= HISTORY_MAX {
            self.undo.remove(0);
        }
        self.undo.push(std::mem::replace(current, next));
        true
    }

    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// 只读栈态（T56r 面板撤销 / 前进钮置灰联动：空栈 = 置灰）。
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kz_core::board::{Pt, ShapeObj};
    use kz_core::ShapeKind;

    fn rect(x: f32) -> BoardObject {
        BoardObject::Shape(ShapeObj {
            shape: ShapeKind::Rect,
            pos: Pt { x, y: 0.0 },
            ..ShapeObj::default()
        })
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut h = History::default();
        let mut objects = vec![rect(0.0)];
        h.push(objects.clone()); // 快照 A：1 个（改属性前）
        objects.push(rect(10.0));
        h.push(objects.clone()); // 快照 B：2 个（第二个对象尚未加回……此快照在改动前拍下）
        objects[0] = rect(99.0); // 改属性 → 现值 [99, 10]

        assert!(h.undo(&mut objects));
        assert_eq!(objects.len(), 2);
        assert_eq!(objects[0], rect(0.0), "撤销应回到改属性前");
        assert!(h.undo(&mut objects));
        assert_eq!(objects.len(), 1, "再撤一步 = 加第二个对象之前");
        assert!(!h.undo(&mut objects), "空栈撤销应返回 false 不动");
        assert_eq!(objects.len(), 1);

        assert!(h.redo(&mut objects));
        assert_eq!(objects.len(), 2);
        assert!(h.redo(&mut objects));
        assert_eq!(objects[0], rect(99.0), "重做应回到改动后");
        assert!(!h.redo(&mut objects));
    }

    #[test]
    fn push_clears_redo() {
        let mut h = History::default();
        let mut objects: Vec<BoardObject> = Vec::new();
        h.push(objects.clone());
        objects.push(rect(1.0));
        assert!(h.undo(&mut objects)); // redo 里有一条「1 个」
        h.push(objects.clone()); // 新操作分叉 → redo 必须清空
        assert!(!h.redo(&mut objects), "新操作后 redo 应清空");
    }

    #[test]
    fn cap_trims_oldest() {
        let mut h = History::default();
        let mut objects = Vec::new();
        for i in 0..(HISTORY_MAX + 5) {
            h.push(objects.clone());
            objects.push(rect(i as f32));
        }
        // 最早的 5 条被挤掉：撤 HISTORY_MAX 步后应见 rect(HISTORY_MAX+4) 前的状态……
        let mut steps = 0;
        while h.undo(&mut objects) {
            steps += 1;
        }
        assert_eq!(steps, HISTORY_MAX);
        assert_eq!(objects.len(), 5, "最老 5 条快照应被淘汰");
    }
}
