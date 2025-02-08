use rand::prelude::Distribution;

pub const SORT_DATA_SIZE: usize = 16;
pub type SortData = [u8; SORT_DATA_SIZE];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sort {
    pub data: SortData,
    algo: Algo,
}

impl Sort {
    pub fn new(algo: Algo) -> Self {
        let mut data = fill_array();
        shuffle_array(&mut data);
        Self { data, algo }
    }

    pub fn new_bubble() -> Self {
        Self::new(Algo::Bubblesort(Bubblesort::new()))
    }

    pub fn new_quick() -> Self {
        Self::new(Algo::Quicksort(Quicksort::new()))
    }

    pub fn reshuffle(&mut self) {
        shuffle_array(&mut self.data);
        match &mut self.algo {
            Algo::Bubblesort(s) => *s = Bubblesort::new(),
            Algo::Quicksort(s) => *s = Quicksort::new(),
        }
    }

    pub fn done(&self) -> bool {
        let mut iter = self.data.into_iter();
        let first = iter.next();
        if let Some(mut prev) = first {
            iter.all(|next| {
                let result = prev < next;
                prev = next;
                result
            })
        } else {
            // An empty array is always sorted.
            true
        }
    }

    pub fn next(&mut self) -> bool {
        match &mut self.algo {
            Algo::Bubblesort(s) => s.next(&mut self.data),
            Algo::Quicksort(s) => s.next(&mut self.data),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Algo {
    Bubblesort(Bubblesort),
    Quicksort(Quicksort),
}

fn fill_array() -> SortData {
    let mut data = [0; SORT_DATA_SIZE];
    for i in 0..SORT_DATA_SIZE {
        data[i] = i as _;
    }
    data
}

fn shuffle_array(data: &mut SortData) {
    let mut rng = rand::thread_rng();
    let dist = rand::distributions::Uniform::new(0, SORT_DATA_SIZE);
    for _ in 0..1000 {
        let (i, j) = (dist.sample(&mut rng), dist.sample(&mut rng));
        data.swap(i, j);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bubblesort {
    loop_index: usize,
}

impl Bubblesort {
    pub fn new() -> Self {
        Self { loop_index: 1 }
    }

    fn next(&mut self, data: &mut SortData) -> bool {
        for i in self.loop_index..SORT_DATA_SIZE {
            if data[i - 1] > data[i] {
                data.swap(i - 1, i);
                self.loop_index = i + 1;
                return false;
            }
        }
        if self.loop_index == 1 {
            // loop went through entire array without swap
            true
        } else {
            // reset loop
            self.loop_index = 1;
            self.next(data)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quicksort {
    Init,
    Pivot {
        pivot: u8,
        index: usize,
        pivot_index: usize,
    },
    Left {
        sort: Box<Quicksort>,
        pivot_index: usize,
    },
    Right {
        sort: Box<Quicksort>,
        pivot_index: usize,
    },
    Done,
}

impl Quicksort {
    pub fn new() -> Self {
        Self::Init
    }

    fn next(&mut self, data: &mut [u8]) -> bool {
        match self {
            Self::Init => {
                if data.len() < 2 {
                    *self = Self::Done;
                    return true;
                }
                *self = Self::Pivot {
                    pivot: *data.last().unwrap(),
                    index: 0,
                    pivot_index: 0,
                };
                self.next(data)
            }
            Self::Pivot {
                pivot,
                index,
                pivot_index,
            } => {
                for i in *index..(data.len() - 1) {
                    if data[i] <= *pivot {
                        let needs_swap = data[i] != data[*pivot_index];
                        if needs_swap {
                            data.swap(i, *pivot_index);
                        }
                        *pivot_index += 1;
                        if needs_swap {
                            *index = i + 1;
                            return false;
                        }
                    }
                }

                let pivot_index = *pivot_index;
                *self = Self::Left {
                    pivot_index,
                    sort: Box::new(Quicksort::new()),
                };

                if data[pivot_index] != data[data.len() - 1] {
                    data.swap(pivot_index, data.len() - 1);
                    false
                } else {
                    self.next(data)
                }
            }
            Self::Left { sort, pivot_index } => {
                if !sort.next(&mut data[..*pivot_index]) {
                    return false;
                }
                *self = Self::Right {
                    pivot_index: *pivot_index,
                    sort: Box::new(Quicksort::new()),
                };
                self.next(data)
            }
            Self::Right { sort, pivot_index } => {
                if !sort.next(&mut data[*pivot_index + 1..]) {
                    return false;
                }
                *self = Self::Done;
                true
            }
            Self::Done => true,
        }
    }
}
