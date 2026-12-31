//! Tables of numbers with any count of dimensions.

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    F(Vec<f32>),
    I(Vec<i64>),
}

/// What goes in and out of each step of a network. The dimensions are always
/// (picture, channel, row, column) where there are four, but with `last` the
/// channels of a point lie next to each other in memory, which is faster.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub dims: Vec<usize>,
    pub(crate) last: bool,
    pub(crate) data: Data,
}

impl Table {
    pub fn new(dims: &[usize], v: Vec<f32>) -> Table {
        assert_eq!(dims.iter().product::<usize>(), v.len());
        Table { dims: dims.to_vec(), last: false, data: Data::F(v) }
    }

    /// One picture, with the channels of each point next to each other.
    pub fn picture(channels: usize, high: usize, wide: usize, v: Vec<f32>) -> Table {
        assert_eq!(channels * high * wide, v.len());
        Table { dims: vec![1, channels, high, wide], last: true, data: Data::F(v) }
    }

    pub(crate) fn whole(dims: &[usize], v: Vec<i64>) -> Table {
        assert_eq!(dims.iter().product::<usize>(), v.len());
        Table { dims: dims.to_vec(), last: false, data: Data::I(v) }
    }

    pub fn numbers(&self) -> &[f32] {
        match &self.data {
            Data::F(v) => v,
            Data::I(_) => panic!("these are whole numbers"),
        }
    }

    pub(crate) fn numbers_mut(&mut self) -> &mut Vec<f32> {
        match &mut self.data {
            Data::F(v) => v,
            Data::I(_) => panic!("these are whole numbers"),
        }
    }

    pub(crate) fn wholes(&self) -> &[i64] {
        match &self.data {
            Data::I(v) => v,
            Data::F(_) => panic!("these are not whole numbers"),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.dims.iter().product()
    }

    /// The dimensions in the order they have in memory, from far to near.
    pub(crate) fn order(&self) -> Vec<usize> {
        if self.last { vec![0, 2, 3, 1] } else { (0..self.dims.len()).collect() }
    }

    /// How far apart the numbers of each dimension are.
    pub(crate) fn steps(&self) -> Vec<usize> {
        let mut s = vec![0; self.dims.len()];
        let mut n = 1;
        for d in self.order().into_iter().rev() {
            s[d] = n;
            n *= self.dims[d];
        }
        s
    }

    /// The same with its dimensions in memory in the usual order.
    pub(crate) fn plain(&self) -> std::borrow::Cow<'_, Table> {
        if !self.last {
            return std::borrow::Cow::Borrowed(self);
        }
        let order: Vec<usize> = (0..4).collect();
        std::borrow::Cow::Owned(Table { dims: self.dims.clone(), last: false, data: Data::F(self.arranged(&order)) })
    }

    /// The same with the channels last.
    pub(crate) fn channels_last(&self) -> std::borrow::Cow<'_, Table> {
        assert_eq!(self.dims.len(), 4, "a picture is needed");
        if self.last {
            return std::borrow::Cow::Borrowed(self);
        }
        std::borrow::Cow::Owned(Table { dims: self.dims.clone(), last: true, data: Data::F(self.arranged(&[0, 2, 3, 1])) })
    }

    /// The numbers with the dimensions in this order, from far to near.
    pub(crate) fn arranged(&self, order: &[usize]) -> Vec<f32> {
        let (v, steps) = (self.numbers(), self.steps());
        let mut out = Vec::with_capacity(v.len());
        let Some((near, far)) = order.split_last() else { return v.to_vec() };
        let (n, step) = (self.dims[*near], steps[*near]);
        every(&far.iter().map(|d| (self.dims[*d], [steps[*d]])).collect::<Vec<_>>(), &mut |[at]| {
            if step == 1 {
                out.extend_from_slice(&v[at..at + n]);
            } else {
                out.extend((0..n).map(|i| v[at + i * step]));
            }
        });
        out
    }
}

/// Go over all places of these dimensions, each with how far one step in it is
/// in each of `N` tables.
pub(crate) fn every<const N: usize>(dims: &[(usize, [usize; N])], f: &mut dyn FnMut([usize; N])) {
    fn go<const N: usize>(dims: &[(usize, [usize; N])], mut at: [usize; N], f: &mut dyn FnMut([usize; N])) {
        let Some(((n, steps), rest)) = dims.split_first() else { return f(at) };
        for _ in 0..*n {
            go(rest, at, f);
            at.iter_mut().zip(steps).for_each(|(a, s)| *a += s);
        }
    }
    go(dims, [0; N], f);
}
