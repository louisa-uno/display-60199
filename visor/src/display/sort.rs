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

    pub fn reshuffle(&mut self) {
        shuffle_array(&mut self.data);
    }

    pub fn next(&mut self) -> bool {
        match &mut self.algo {
            Algo::Bubblesort(s) => s.next(&mut self.data),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Algo {
    Bubblesort(Bubblesort),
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
