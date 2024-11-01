use rand::prelude::Distribution;

pub const SORT_DATA_SIZE: usize = 16;

fn fill_array() -> [u8; SORT_DATA_SIZE] {
    let mut data = [0; SORT_DATA_SIZE];
    for i in 0..SORT_DATA_SIZE {
        data[i] = i as _;
    }
    data
}

fn shuffle_array(data: &mut [u8; SORT_DATA_SIZE]) {
    let mut rng = rand::thread_rng();
    let dist = rand::distributions::Uniform::new(0, SORT_DATA_SIZE);
    for _ in 0..1000 {
        let (i, j) = (dist.sample(&mut rng), dist.sample(&mut rng));
        data.swap(i, j);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bubblesort {
    pub data: [u8; SORT_DATA_SIZE],
    loop_index: usize,
}

impl Bubblesort {
    pub fn new() -> Self {
        let mut data = fill_array();
        shuffle_array(&mut data);
        Self {
            data,
            loop_index: 1,
        }
    }
}

impl Iterator for Bubblesort {
    type Item = ();

    fn next(&mut self) -> Option<Self::Item> {
        for i in self.loop_index..SORT_DATA_SIZE {
            if self.data[i - 1] > self.data[i] {
                self.data.swap(i - 1, i);
                self.loop_index = i + 1;
                return Some(());
            }
        }
        if self.loop_index == 1 {
            // loop went through entire array without swap
            None
        } else {
            // reset loop
            self.loop_index = 1;
            self.next()
        }
    }
}
