//! Immutable logical sample batches.

use crate::TrainingSample;

use super::DatasetError;

/// An immutable contiguous group of logical training samples.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleBatch {
    samples: Vec<TrainingSample>,
}

impl SampleBatch {
    pub(super) fn new(samples: Vec<TrainingSample>) -> Self {
        Self { samples }
    }

    /// Construct a batch from already validated immutable samples.
    #[must_use]
    pub fn from_samples(samples: Vec<TrainingSample>) -> Self {
        Self::new(samples)
    }

    /// Return the number of samples.
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Return whether this batch is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Borrow samples in saved order.
    #[must_use]
    pub fn samples(&self) -> &[TrainingSample] {
        &self.samples
    }

    /// Consume the batch and return samples in saved order.
    #[must_use]
    pub fn into_samples(self) -> Vec<TrainingSample> {
        self.samples
    }
}

/// Iterator over fallible logical sample batches.
pub struct BatchIter {
    pub(super) inner: std::vec::IntoIter<Result<SampleBatch, DatasetError>>,
}

impl Iterator for BatchIter {
    type Item = Result<SampleBatch, DatasetError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl ExactSizeIterator for BatchIter {}
impl std::iter::FusedIterator for BatchIter {}
