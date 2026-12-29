//! End-to-end checks against the real models and public test images.
//!
//! Ignored unless `KHO_ANH_ML_MODELS` points at a [`ModelStore`] directory at build time. Images come from
//! `KHO_ANH_ML_IMAGES` (default: `images` next to the model directory), named after their content: `beach.jpg`,
//! `cat.jpg`, `mountain.jpg`, `birthday_cake.jpg`, `wedding.jpg`, `pho.jpg`, `group.jpg`, `obama_1.jpg`,
//! `obama_2.jpg`, `merkel.jpg`, plus any distractors.

use std::path::PathBuf;

use kho_anh_ml::{
    Backend, Clip, DEFAULT_MAX_DISTANCE, FaceAnalyzer, FaceAssignment, ModelStore, RgbImage, cluster_faces,
    cosine_similarity,
};

struct Decoded {
    name: String,
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

impl Decoded {
    fn view(&self) -> RgbImage<'_> {
        RgbImage {
            width: self.width,
            height: self.height,
            data: &self.rgb,
        }
    }
}

fn models_dir() -> PathBuf {
    PathBuf::from(std::env::var("KHO_ANH_ML_MODELS").expect("KHO_ANH_ML_MODELS must be set at run time too"))
}

fn images_dir() -> PathBuf {
    std::env::var("KHO_ANH_ML_IMAGES").map_or_else(
        |_| models_dir().parent().expect("model dir has a parent").join("images"),
        PathBuf::from,
    )
}

fn decode(name: &str) -> Decoded {
    let image = imagia::decode_file(images_dir().join(name)).expect("test image decodes");
    let rgb = imagia::ops::to_8bit(&image).to_color(imagia::ColorType::Rgb);
    Decoded {
        name: name.to_string(),
        width: rgb.width(),
        height: rgb.height(),
        rgb: rgb.as_u8().expect("8-bit samples").to_vec(),
    }
}

fn decode_all() -> Vec<Decoded> {
    let mut names: Vec<String> = std::fs::read_dir(images_dir())
        .expect("image directory is readable")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".jpg"))
        .collect();
    names.sort();
    names.iter().map(|name| decode(name)).collect()
}

#[cfg_attr(not(kho_anh_ml_models), ignore = "set KHO_ANH_ML_MODELS to the model directory")]
#[test]
fn clip_finds_the_right_image_for_vietnamese_and_english_queries() {
    let clip = Clip::load(&ModelStore::new(models_dir())).unwrap();
    assert_eq!(clip.dim(), 768);
    let images = decode_all();
    let views: Vec<RgbImage<'_>> = images.iter().map(Decoded::view).collect();
    let embeddings = clip.embed_images(&views).unwrap();
    for embedding in &embeddings {
        let norm: f32 = embedding.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-4);
    }
    let queries = [
        ("bãi biển", "beach"),
        ("con mèo", "cat"),
        ("sinh nhật", "birthday_cake"),
        ("núi", "mountain"),
        ("đám cưới", "wedding"),
        ("ăn uống", "pho"),
        ("beach", "beach"),
        ("a cat", "cat"),
        ("birthday", "birthday_cake"),
        ("mountain", "mountain"),
        ("wedding", "wedding"),
        ("food", "pho"),
    ];
    for (query, expected) in queries {
        let text = clip.embed_text(query).unwrap();
        let best = embeddings
            .iter()
            .zip(&images)
            .max_by(|a, b| cosine_similarity(a.0, &text).total_cmp(&cosine_similarity(b.0, &text)))
            .unwrap();
        assert!(
            best.1.name.starts_with(expected),
            "{query:?} ranked {} first",
            best.1.name
        );
    }
}

#[cfg_attr(not(kho_anh_ml_models), ignore = "set KHO_ANH_ML_MODELS to the model directory")]
#[test]
fn faces_are_detected_and_the_same_person_matches() {
    let analyzer = FaceAnalyzer::load(&ModelStore::new(models_dir())).unwrap();
    let group = decode("group.jpg");
    let faces = analyzer.analyze(group.view()).unwrap();
    assert!(faces.len() >= 12, "only {} faces in the group photo", faces.len());
    for face in &faces {
        assert!(face.score >= 0.7);
        assert_eq!(face.embedding.len(), 512);
        let [x1, y1, x2, y2] = face.bbox;
        assert!(x1 < x2 && y1 < y2 && x2 <= group.width as f32 && y2 <= group.height as f32);
    }
    assert!(analyzer.analyze(decode("beach.jpg").view()).unwrap().is_empty());

    let largest = |name: &str| {
        let image = decode(name);
        let faces = analyzer.analyze(image.view()).unwrap();
        faces
            .into_iter()
            .max_by(|a, b| {
                let area = |f: &kho_anh_ml::DetectedFace| (f.bbox[2] - f.bbox[0]) * (f.bbox[3] - f.bbox[1]);
                area(a).total_cmp(&area(b))
            })
            .unwrap()
            .embedding
    };
    let (obama_1, obama_2, merkel) = (largest("obama_1.jpg"), largest("obama_2.jpg"), largest("merkel.jpg"));
    let same = cosine_similarity(&obama_1, &obama_2);
    let different = cosine_similarity(&obama_1, &merkel);
    assert!(same > 1.0 - DEFAULT_MAX_DISTANCE, "same person similarity {same}");
    assert!(different < 0.3, "different people similarity {different}");

    let people = [(1, obama_1)];
    assert_eq!(
        cluster_faces(&[obama_2, merkel], &people, DEFAULT_MAX_DISTANCE, 3),
        [FaceAssignment::Existing(1), FaceAssignment::Unassigned]
    );
}

#[cfg_attr(not(kho_anh_ml_models), ignore = "set KHO_ANH_ML_MODELS to the model directory")]
#[expect(clippy::print_stdout, reason = "diagnostic timing in manual real-model test")]
#[test]
fn default_backend_matches_cpu_with_separate_cache_dir() {
    let cache = std::env::temp_dir().join(format!("kho_anh_ml_cache_{}", std::process::id()));
    let store = ModelStore::new(models_dir()).with_cache_dir(&cache);
    let missing = store.missing_files();
    assert!(missing.is_empty(), "missing models: {missing:?}");

    let (width, height) = (320_u32, 240_u32);
    let mut rgb_a = Vec::with_capacity((width * height * 3) as usize);
    let mut rgb_b = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            rgb_a.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8]);
            rgb_b.extend_from_slice(&[255 - (x % 256) as u8, ((x * 3) % 256) as u8, (y % 200) as u8]);
        }
    }
    let img_a = RgbImage {
        width,
        height,
        data: &rgb_a,
    };
    let img_b = RgbImage {
        width,
        height,
        data: &rgb_b,
    };

    let t0 = std::time::Instant::now();
    let clip_hw = Clip::load_with(&store, Backend::default()).unwrap();
    clip_hw.load_image_model().unwrap();
    let clip_load_ms = t0.elapsed().as_millis();
    let clip_cpu = Clip::load_with(&store, Backend::Cpu).unwrap();
    for query in ["bãi biển trên đảo Phú Quốc", "bai bien phu quoc", "nhóm bạn chụp ảnh"] {
        let hw_t = clip_hw.embed_text(query).unwrap();
        let cpu_t = clip_cpu.embed_text(query).unwrap();
        let sim = cosine_similarity(&hw_t, &cpu_t);
        assert!(sim > 0.9999, "text cosine {sim} for {query:?}");
    }

    let t_hw = std::time::Instant::now();
    let hw_batch = clip_hw.embed_images(&[img_a, img_b]).unwrap();
    let hw_img_ms = t_hw.elapsed().as_millis();
    let t_cpu = std::time::Instant::now();
    let cpu_batch = clip_cpu.embed_images(&[img_a, img_b]).unwrap();
    let cpu_img_ms = t_cpu.elapsed().as_millis();
    for (idx, (hw, cpu)) in hw_batch.iter().zip(&cpu_batch).enumerate() {
        let sim = cosine_similarity(hw, cpu);
        println!(
            "CLIP image {idx} {:?} vs CPU cosine={sim:.6} (load={clip_load_ms}ms, hw={hw_img_ms}ms, cpu={cpu_img_ms}ms)",
            Backend::default()
        );
        assert!(sim > 0.999, "CLIP image {idx} default vs CPU cosine {sim}");
    }

    let t_f = std::time::Instant::now();
    let faces_hw = FaceAnalyzer::load_with(&store, Backend::default()).unwrap();
    let faces_load_ms = t_f.elapsed().as_millis();
    let faces_cpu = FaceAnalyzer::load_with(&store, Backend::Cpu).unwrap();
    let t_fa = std::time::Instant::now();
    let hw_faces = faces_hw.analyze(img_a).unwrap().len();
    let faces_run_ms = t_fa.elapsed().as_millis();
    println!(
        "Faces {:?} load={faces_load_ms}ms, analyze={faces_run_ms}ms",
        Backend::default()
    );
    assert_eq!(hw_faces, faces_cpu.analyze(img_a).unwrap().len());

    let _ = std::fs::remove_dir_all(&cache);
}
