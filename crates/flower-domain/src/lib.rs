pub mod domain;
pub mod flower;
pub type AppResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub trait FlowerRepository {
    fn list(&self) -> AppResult<Vec<flower::Flower>>;
    fn find_by_id(&self, id: &str) -> AppResult<Option<flower::Flower>>;
}
