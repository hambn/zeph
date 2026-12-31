//! A network that is ready to run: its steps in order, those that belong
//! together made one, and their weights laid out for the processor.

use crate::every::{One, Two, each, softmax};
use crate::file::{self, Step};
use crate::mat::Packed;
use crate::ops::{Conv, Grow, Way, product, times};
use crate::shape;
use crate::table::{Data, Table};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug)]
enum Op {
    One(One),
    Two(Two),
    Conv(Conv),
    Grow(Grow),
    /// Times the first and plus the second, for each channel.
    Even(Vec<f32>, Vec<f32>),
    /// Over which dimensions, and whether they stay.
    Mean(Vec<i64>, bool),
    /// Whether it is the most.
    Pool(Way, bool),
    Larger,
    Join(i64),
    Turn(Vec<i64>),
    /// With the right one laid out, if it is always the same.
    Product(Option<Packed>),
    Softmax,
    Shape,
    Part(Vec<i64>, Vec<i64>, Vec<i64>),
    /// Whether dimensions are added.
    Squeeze(Vec<i64>, bool),
    Reshape,
    Same,
}

struct Node {
    op: Op,
    takes: Vec<usize>,
    gives: usize,
    /// Which of those it takes are not needed after it.
    ends: Vec<bool>,
}

/// Memory of steps before, for those to come: asking for new memory each time
/// takes longer than some of the steps.
#[derive(Default)]
pub struct Spare(Vec<Vec<f32>>);

impl Spare {
    /// An empty list with room for so many.
    pub fn empty(&mut self, n: usize) -> Vec<f32> {
        let fits = self.0.iter().enumerate().filter(|(_, v)| v.capacity() >= n && v.capacity() / 4 <= n).min_by_key(|(_, v)| v.capacity());
        match fits.map(|(i, _)| i) {
            Some(i) => {
                let mut v = self.0.swap_remove(i);
                v.clear();
                v
            }
            None => Vec::with_capacity(n),
        }
    }

    pub fn back(&mut self, v: Vec<f32>) {
        // Small ones are quick to get, and many kept would add up.
        if v.capacity() < 4096 {
            return;
        }
        if self.0.len() > 5 {
            let least = self.0.iter().enumerate().min_by_key(|(_, v)| v.capacity()).map_or(0, |(i, _)| i);
            self.0.swap_remove(least);
        }
        self.0.push(v);
    }

    pub fn keep(&mut self, t: Table) {
        if let Data::F(v) = t.data {
            self.back(v);
        }
    }
}

pub struct Net {
    nodes: Vec<Node>,
    fixed: Vec<Option<Arc<Table>>>,
    takes: usize,
    gives: usize,
}

const MISSING: &str = "It is not complete";

impl Net {
    /// From an ONNX file with one table in and one out.
    pub fn new(b: &[u8]) -> Result<Net, String> {
        let file = file::read(b)?;
        let ([takes], [gives]) = (&file.takes[..], &file.gives[..]) else { return Err("It takes or gives more than one table".into()) };
        let mut names: HashMap<String, usize> = HashMap::new();
        let mut fixed: Vec<Option<Arc<Table>>> = Vec::new();
        let mut place = |name: &str, fixed: &mut Vec<Option<Arc<Table>>>| {
            *names.entry(name.into()).or_insert_with(|| {
                fixed.push(None);
                fixed.len() - 1
            })
        };
        for (name, t) in file.fixed {
            let i = place(&name, &mut fixed);
            fixed[i] = Some(Arc::new(t));
        }
        let takes = place(takes, &mut fixed);
        let mut nodes: Vec<Node> = Vec::new();
        for mut s in file.steps {
            let to = place(s.gives.first().ok_or(MISSING)?, &mut fixed);
            if s.kind == "Constant" {
                fixed[to] = Some(Arc::new(s.table("value").ok_or("It has a fixed table that is not known")?));
                continue;
            }
            // Those that are left out at the end have no name.
            let from: Vec<usize> = s.takes.iter().filter(|t| !t.is_empty()).map(|t| place(t, &mut fixed)).collect();
            let (op, used) = op(&s, &from, &fixed)?;
            let node = Node { op, takes: from[..used.min(from.len())].to_vec(), gives: to, ends: Vec::new() };
            if node.takes.iter().all(|t| fixed[*t].is_some()) {
                // What is always the same is worked out once.
                let all = node.takes.iter().map(|t| fixed[*t].clone().unwrap()).collect();
                fixed[to] = Some(Arc::new(run(&node.op, all, &mut Spare::default())));
            } else {
                nodes.push(node);
            }
        }
        let gives = place(gives, &mut fixed);
        let mut net = Net { nodes, fixed, takes, gives };
        net.shorten();
        net.ready()?;
        Ok(net)
    }

    /// Make one step of those that belong together.
    fn shorten(&mut self) {
        // The same under another name.
        let mut i = 0;
        while i < self.nodes.len() {
            if matches!(self.nodes[i].op, Op::Same) && self.nodes[i].gives != self.gives {
                let n = self.nodes.remove(i);
                self.nodes.iter_mut().flat_map(|m| &mut m.takes).filter(|t| **t == n.gives).for_each(|t| *t = n.takes[0]);
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.nodes.len() {
            if self.merge(i) || self.gelu(i) {
                continue;
            }
            i += 1;
        }
    }

    /// The only step that takes what this one gives.
    fn only(&self, i: usize) -> Option<usize> {
        let gives = self.nodes[i].gives;
        let mut all = self.nodes.iter().enumerate().skip(i + 1).filter(|(_, n)| n.takes.contains(&gives));
        let next = all.next()?.0;
        (all.next().is_none() && gives != self.gives).then_some(next)
    }

    /// Take what is done to each channel after a filter into the filter.
    fn merge(&mut self, i: usize) -> bool {
        let Op::Conv(c) = &self.nodes[i].op else { return false };
        let n = c.more.len();
        let Some(next) = self.only(i) else { return false };
        // What is done with a number for each channel.
        let each = |t: usize| {
            let t = self.fixed[t].as_ref()?;
            let v = t.numbers();
            match (v.len(), &t.dims[..]) {
                (1, _) => Some(vec![v[0]; n]),
                (_, [1, c, 1, 1] | [c, 1, 1]) if *c == n => Some(v.to_vec()),
                _ => None,
            }
        };
        let m = &self.nodes[next];
        let other = m.takes.iter().find(|t| **t != self.nodes[i].gives).copied();
        let (times, plus) = match (&m.op, other) {
            (Op::Even(times, plus), _) => (times.clone(), plus.clone()),
            (Op::Two(Two::Add), Some(o)) => match each(o) {
                Some(v) => (vec![1.0; n], v),
                None => return false,
            },
            (Op::Two(Two::Mul), Some(o)) => match each(o) {
                Some(v) => (v, vec![0.0; n]),
                None => return false,
            },
            _ => return false,
        };
        let gives = m.gives;
        self.nodes.remove(next);
        let node = &mut self.nodes[i];
        node.gives = gives;
        let Op::Conv(c) = &mut node.op else { return false };
        c.scale(&times);
        for ((m, t), p) in c.more.iter_mut().zip(times).zip(plus) {
            *m = *m * t + p;
        }
        true
    }

    /// x / √2, erf, + 1, · x and · ½ are one step.
    fn gelu(&mut self, i: usize) -> bool {
        let one = |t: usize, v: f32| self.fixed[t].as_ref().is_some_and(|t| matches!(&t.data, Data::F(f) if f.len() == 1 && (f[0] - v).abs() < 1e-3));
        let with = |i: usize, kind: Two, v: f32| matches!(self.nodes[i].op, Op::Two(k) if k == kind) && self.nodes[i].takes.iter().any(|t| one(*t, v));
        let found = (|| {
            let x = self.nodes[i].takes[0];
            let erf = self.only(i).filter(|_| with(i, Two::Div, std::f32::consts::SQRT_2))?;
            let add = self.only(erf).filter(|_| matches!(self.nodes[erf].op, Op::One(One::Erf)))?;
            let mul = self.only(add).filter(|_| with(add, Two::Add, 1.0))?;
            let half = self.only(mul).filter(|m| matches!(self.nodes[mul].op, Op::Two(Two::Mul)) && self.nodes[mul].takes.contains(&x) && with(*m, Two::Mul, 0.5))?;
            Some((x, [erf, add, mul, half]))
        })();
        let Some((x, mut all)) = found else { return false };
        self.nodes[i] = Node { op: Op::One(One::Gelu), takes: vec![x], gives: self.nodes[all[3]].gives, ends: Vec::new() };
        all.sort_unstable();
        all.iter().rev().for_each(|n| drop(self.nodes.remove(*n)));
        true
    }

    /// Note where each table is needed for the last time, and let go of those
    /// that no step needs.
    fn ready(&mut self) -> Result<(), String> {
        let mut seen = vec![false; self.fixed.len()];
        seen[self.gives] = true;
        for n in self.nodes.iter_mut().rev() {
            n.ends = n.takes.iter().map(|t| !std::mem::replace(&mut seen[*t], true)).collect();
        }
        for (f, s) in self.fixed.iter_mut().zip(&seen) {
            if !s {
                *f = None;
            }
        }
        // All of them are given by a step before.
        let mut has: Vec<bool> = self.fixed.iter().map(Option::is_some).collect();
        has[self.takes] = true;
        for n in &self.nodes {
            if n.takes.iter().any(|t| !has[*t]) {
                return Err(MISSING.into());
            }
            has[n.gives] = true;
        }
        if has[self.gives] { Ok(()) } else { Err(MISSING.into()) }
    }

    pub fn run(&self, x: Table) -> Table {
        self.run_with(x, &mut Spare::default(), &mut |_, _| {})
    }

    fn run_with(&self, x: Table, spare: &mut Spare, seen: &mut dyn FnMut(&Op, std::time::Duration)) -> Table {
        let mut now: Vec<Option<Arc<Table>>> = self.fixed.clone();
        now[self.takes] = Some(Arc::new(x));
        for n in &self.nodes {
            let all = n.takes.iter().zip(&n.ends).map(|(t, ends)| if *ends && self.fixed[*t].is_none() { now[*t].take() } else { now[*t].clone() }.expect("a table that was there")).collect();
            let t = std::time::Instant::now();
            now[n.gives] = Some(Arc::new(run(&n.op, all, spare)));
            seen(&n.op, t.elapsed());
        }
        let out = now[self.gives].take().expect("a table that was there");
        let out = Arc::try_unwrap(out).unwrap_or_else(|a| (*a).clone());
        if out.last { out.plain().into_owned() } else { out }
    }

    /// Where the time goes, by the kind of step.
    pub fn measure(&self, x: Table) -> Vec<(String, std::time::Duration)> {
        let mut all: HashMap<String, std::time::Duration> = HashMap::new();
        self.run_with(x, &mut Spare::default(), &mut |op, t| {
            let s = match op {
                Op::Conv(c) => format!("Conv {:?} by {:?} {}", c.way.size, c.way.step, if matches!(c.by, crate::ops::Filter::All(_)) { "all" } else { "alone" }),
                Op::One(o) => format!("{o:?}"),
                Op::Two(o) => format!("{o:?}"),
                o => format!("{o:?}").chars().take_while(|c| c.is_alphabetic()).collect(),
            };
            *all.entry(s).or_default() += t;
        });
        let mut v: Vec<_> = all.into_iter().collect();
        v.sort_by_key(|v| std::cmp::Reverse(v.1));
        v
    }
}

/// What a step does, and how many of the tables it takes go into it each time.
fn op(s: &Step, from: &[usize], fixed: &[Option<Arc<Table>>]) -> Result<(Op, usize), String> {
    let table = |i: usize| from.get(i).and_then(|t| fixed[*t].as_ref()).ok_or("It has weights that change, which is not known".to_string());
    // Newer files give these as tables, older ones by the side.
    let list = |i: usize, name: &str| -> Result<Vec<i64>, String> {
        match s.wholes(name) {
            Some(v) => Ok(v.to_vec()),
            None if from.len() > i => match &table(i)?.data {
                Data::I(v) => Ok(v.clone()),
                Data::F(_) => Err(MISSING.into()),
            },
            None => Ok(Vec::new()),
        }
    };
    let way = |size: (usize, usize)| -> Result<Way, String> {
        let two = |name: &str| s.wholes(name).and_then(|v| Some((v.first()?.max(&1).unsigned_abs() as usize, v.get(1)?.max(&1).unsigned_abs() as usize))).unwrap_or((1, 1));
        let same = match s.text("auto_pad") {
            "" | "NOTSET" | "VALID" => false,
            "SAME_UPPER" => true,
            _ => return Err("It has a filter that begins in a way that is not known".into()),
        };
        if two("dilations") != (1, 1) || s.whole("ceil_mode", 0) != 0 || s.whole("count_include_pad", 0) != 0 {
            return Err("It has a filter of a kind that is not known".into());
        }
        let p = s.wholes("pads").map(|p| p.iter().map(|p| (*p).max(0) as usize).collect::<Vec<_>>()).filter(|p| p.len() == 4).unwrap_or(vec![0; 4]);
        Ok(Way { size, step: two("strides"), before: (p[0], p[1]), after: (p[2], p[3]), same })
    };
    let window = || {
        let k = s.wholes("kernel_shape").filter(|k| k.len() == 2).ok_or("It has a filter that is not for pictures")?;
        way((k[0].max(1) as usize, k[1].max(1) as usize))
    };
    let more = |n: usize| if from.len() > 2 { table(2).map(|t| t.numbers().to_vec()) } else { Ok(vec![0.0; n]) };
    Ok(match s.kind.as_str() {
        "Relu" => (Op::One(One::Relu), 1),
        "Sigmoid" => (Op::One(One::Sigmoid), 1),
        "HardSigmoid" => (Op::One(One::HardSigmoid(s.float("alpha", 0.2), s.float("beta", 0.5))), 1),
        "Erf" => (Op::One(One::Erf), 1),
        "Sqrt" => (Op::One(One::Sqrt), 1),
        "Add" => (Op::Two(Two::Add), 2),
        "Sub" => (Op::Two(Two::Sub), 2),
        "Mul" => (Op::Two(Two::Mul), 2),
        "Div" => (Op::Two(Two::Div), 2),
        "Pow" => (Op::Two(Two::Pow), 2),
        "Conv" => {
            let w = table(1)?;
            let [out, _, kh, kw] = w.dims[..] else { return Err("It has a filter that is not for pictures".into()) };
            (Op::Conv(Conv::new(way((kh, kw))?, w, s.whole("group", 1).max(1) as usize, more(out)?)?), 1)
        }
        "ConvTranspose" => {
            let w = table(1)?;
            let [_, out, kh, kw] = w.dims[..] else { return Err("It has a filter that is not for pictures".into()) };
            if s.whole("group", 1) != 1 || s.wholes("output_padding").is_some_and(|p| p.iter().any(|p| *p != 0)) {
                return Err("It has a filter of a kind that is not known".into());
            }
            (Op::Grow(Grow::new(way((kh, kw))?, w, more(out)?)?), 1)
        }
        "BatchNormalization" => {
            let v = |i: usize| table(i).map(|t| t.numbers().to_vec());
            let (times, plus, middle, spread) = (v(1)?, v(2)?, v(3)?, v(4)?);
            let few = s.float("epsilon", 1e-5);
            let times: Vec<f32> = times.iter().zip(spread).map(|(t, s)| t / (s + few).sqrt()).collect();
            let plus = plus.iter().zip(&times).zip(middle).map(|((p, t), m)| p - t * m).collect();
            (Op::Even(times, plus), 1)
        }
        "GlobalAveragePool" => (Op::Mean(vec![2, 3], true), 1),
        "ReduceMean" => (Op::Mean(list(1, "axes")?, s.whole("keepdims", 1) != 0), 1),
        "MaxPool" => (Op::Pool(window()?, true), 1),
        "AveragePool" => (Op::Pool(window()?, false), 1),
        "Resize" => {
            if (s.text("mode"), s.text("coordinate_transformation_mode"), s.text("nearest_mode")) != ("nearest", "asymmetric", "floor") {
                return Err("It makes pictures larger in a way that is not known".into());
            }
            (Op::Larger, 4)
        }
        "Concat" => (Op::Join(s.whole("axis", 0)), from.len()),
        "Transpose" => (Op::Turn(s.wholes("perm").ok_or(MISSING)?.to_vec()), 1),
        "MatMul" => match fixed[*from.get(1).ok_or(MISSING)?].as_ref().filter(|b| b.dims.len() == 2) {
            Some(b) => {
                let (v, columns) = (b.numbers(), b.dims[1]);
                (Op::Product(Some(Packed::new(b.dims[0], columns, |r, c| v[r * columns + c]))), 1)
            }
            None => (Op::Product(None), 2),
        },
        "Softmax" => (Op::Softmax, 1),
        "Shape" => (Op::Shape, 1),
        "Slice" => {
            if from.len() > 4 && table(4)?.wholes().iter().any(|s| *s != 1) {
                return Err("It takes every other number, which is not known".into());
            }
            (Op::Part(list(1, "starts")?, list(2, "ends")?, list(3, "axes")?), 1)
        }
        "Squeeze" => (Op::Squeeze(list(1, "axes")?, false), 1),
        "Unsqueeze" => (Op::Squeeze(list(1, "axes")?, true), 1),
        "Reshape" => (Op::Reshape, 2),
        "Identity" | "Dropout" => (Op::Same, 1),
        k => return Err(format!("It needs a step that is not known ({k})")),
    })
}

fn run(op: &Op, mut all: Vec<Arc<Table>>, spare: &mut Spare) -> Table {
    // The first one to write into: itself, if nobody needs it any more.
    let own = |t: Arc<Table>, spare: &mut Spare| {
        Arc::try_unwrap(t).unwrap_or_else(|t| match &t.data {
            Data::F(v) => {
                let mut c = spare.empty(v.len());
                c.extend_from_slice(v);
                Table { dims: t.dims.clone(), last: t.last, data: Data::F(c) }
            }
            Data::I(_) => (*t).clone(),
        })
    };
    let as_is = |t: Arc<Table>, dims: Vec<usize>, spare: &mut Spare| {
        let mut t = own(t, spare);
        if t.last {
            t = t.plain().into_owned();
        }
        assert_eq!(t.len(), dims.iter().product::<usize>());
        t.dims = dims;
        t
    };
    let out = match op {
        Op::One(one) => {
            let mut t = own(all.remove(0), spare);
            each(*one, t.numbers_mut());
            t
        }
        Op::Softmax => {
            let t = own(all.remove(0), spare);
            let mut t = if t.last { t.plain().into_owned() } else { t };
            let n = t.dims[t.dims.len() - 1];
            softmax(t.numbers_mut(), n);
            t
        }
        Op::Two(kind) => {
            let b = all.remove(1);
            shape::two(*kind, all.remove(0), b, spare)
        }
        Op::Even(times, plus) => {
            let t = all.remove(0);
            let dims: Vec<usize> = (0..t.dims.len()).map(|d| if d == 1 { times.len() } else { 1 }).collect();
            let v = |v: &[f32]| Arc::new(Table::new(&dims, v.to_vec()));
            let t = shape::two(Two::Mul, t, v(times), spare);
            shape::two(Two::Add, Arc::new(t), v(plus), spare)
        }
        Op::Conv(c) => c.run(&all[0], spare),
        Op::Grow(g) => g.run(&all[0], spare),
        Op::Mean(axes, keep) => shape::mean(&all[0], axes, *keep),
        Op::Pool(way, most) => shape::pool(&all[0], way, *most, spare),
        Op::Larger => {
            let x = &all[0];
            let to = |i: usize| match &all.last().unwrap().data {
                Data::F(v) => (x.dims[i] as f32 * v[i]) as usize,
                Data::I(v) => v[i] as usize,
            };
            shape::larger(x, to(2), to(3), spare)
        }
        Op::Join(axis) => shape::join(&all, *axis, spare),
        Op::Turn(order) => shape::turned(&all[0], order),
        Op::Product(Some(b)) => times(&all[0], b, spare),
        Op::Product(None) => product(&all[0], &all[1], spare),
        Op::Shape => Table::whole(&[all[0].dims.len()], all[0].dims.iter().map(|d| *d as i64).collect()),
        Op::Part(from, to, axes) => shape::part(&all[0], from, to, axes),
        Op::Squeeze(axes, more) => {
            let t = all.remove(0);
            let dims = shape::squeezed(&t.dims, axes, *more);
            as_is(t, dims, spare)
        }
        Op::Reshape => {
            let t = all.remove(0);
            let dims = shape::reshape(&t, all[0].wholes());
            as_is(t, dims, spare)
        }
        Op::Same => own(all.remove(0), spare),
    };
    all.into_iter().filter_map(Arc::into_inner).for_each(|t| spare.keep(t));
    out
}
