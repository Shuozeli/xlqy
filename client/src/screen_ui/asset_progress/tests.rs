use super::model::project;
use crate::runtime::asset_loading::ProgressView;
use xlqy_core::i18n::{with_ui_locale, Locale};

fn view(total_bytes: Option<u64>, fraction: f32) -> ProgressView {
    ProgressView {
        in_flight: 2,
        finished: 3,
        requests: 5,
        failed: 0,
        received_bytes: 1_572_864,
        total_bytes,
        fraction,
        seconds_left: None,
    }
}

#[test]
fn known_total_prints_files_megabytes_and_percent() {
    // Arrange
    let progress = view(Some(4 * 1024 * 1024), 0.4);

    // Act
    let bar = with_ui_locale(Locale::ZhCn, || project(&progress));

    // Assert
    assert_eq!(bar.title, "正在下载游戏资源");
    assert_eq!(bar.percent, "40%");
    assert_eq!(bar.detail, "3/5 个文件 · 1.5/4.0 MB");
    assert_eq!(bar.hint, "首次进入需要下载，请稍候，游戏可以照常操作");
    assert!(!bar.has_failures);
    assert!((bar.fraction - 0.4).abs() < 1e-6);
}

#[test]
fn unknown_total_prints_received_megabytes() {
    // Arrange
    let progress = view(None, 0.6);

    // Act
    let bar = with_ui_locale(Locale::ZhCn, || project(&progress));

    // Assert
    assert_eq!(bar.detail, "3/5 个文件 · 1.5 MB");
    assert_eq!(bar.percent, "60%");
}

#[test]
fn failed_downloads_replace_the_hint_with_a_warning() {
    // Arrange
    let progress = ProgressView {
        failed: 2,
        ..view(None, 0.5)
    };

    // Act
    let bar = with_ui_locale(Locale::ZhCn, || project(&progress));

    // Assert
    assert!(bar.has_failures);
    assert_eq!(bar.hint, "2 个资源下载失败，请检查网络");
}

#[test]
fn english_session_reads_the_translations() {
    // Arrange
    let (sized, failed) = (
        view(Some(4 * 1024 * 1024), 0.4),
        ProgressView {
            failed: 1,
            ..view(None, 0.4)
        },
    );

    // Act
    let (sized, failed) = with_ui_locale(Locale::En, || (project(&sized), project(&failed)));

    // Assert
    assert_eq!(sized.title, "Downloading game assets");
    assert_eq!(sized.detail, "3/5 files - 1.5/4.0 MB");
    assert_eq!(sized.hint, "First visit downloads assets; you can keep playing");
    assert_eq!(failed.detail, "3/5 files - 1.5 MB");
    assert_eq!(failed.hint, "1 assets failed to download, check your network");
}

#[test]
fn fraction_is_clamped_to_the_track() {
    // Arrange
    let progress = view(None, 1.5);

    // Act
    let bar = project(&progress);

    // Assert
    assert_eq!(bar.fraction, 1.0);
    assert_eq!(bar.percent, "100%");
}

#[test]
fn panel_paints_backdrop_filled_track_and_headline_in_the_top_band() {
    // Arrange: 40% at time 0 (the shine has not entered the fill yet).
    let mut renderer = crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer::new();
    let bar = with_ui_locale(Locale::ZhCn, || project(&view(Some(4 * 1024 * 1024), 0.4)));

    // Act
    let (fb, _, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, _, _| {
        super::view::draw(ctx, plane, &bar);
    });

    // Assert
    let pixel = |x: usize, y: usize| {
        let at = (y * 800 + x) * 4;
        (fb[at], fb[at + 1], fb[at + 2])
    };
    let near = |(r, g, b): (u8, u8, u8), (er, eg, eb): (u8, u8, u8)| {
        r.abs_diff(er) < 24 && g.abs_diff(eg) < 24 && b.abs_diff(eb) < 24
    };
    // Track spans x 238..562 at y 27..34; 40% fills to x ~368.
    assert!(near(pixel(300, 30), (222, 184, 92)), "filled part: {:?}", pixel(300, 30));
    assert!(near(pixel(480, 30), (58, 46, 30)), "empty track: {:?}", pixel(480, 30));
    // Dark panel backdrop between the headline and the track.
    let (r, g, b) = pixel(400, 22);
    assert!(r < 60 && g < 50 && b < 40, "backdrop: {:?}", (r, g, b));
    // Headline glyphs (title colour) in the top row of the panel.
    let title_pixels = (240..520)
        .flat_map(|x| (8..22).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let (r, g, b) = pixel(x, y);
            r > 200 && g > 180 && b > 100
        })
        .count();
    assert!(title_pixels > 80, "headline/percent glyph pixels: {title_pixels}");
}

#[test]
fn the_time_left_stands_in_the_headline() {
    // Arrange
    let lefts = [40, 60, 61].map(|seconds| ProgressView {
        seconds_left: Some(seconds),
        ..view(Some(4 * 1024 * 1024), 0.4)
    });

    // Act
    let titles = with_ui_locale(Locale::ZhCn, || lefts.map(|left| project(&left).title));

    // Assert
    assert_eq!(
        titles,
        [
            "正在下载游戏资源 · 还需约 40 秒",
            "正在下载游戏资源 · 还需约 1 分钟",
            "正在下载游戏资源 · 还需约 2 分钟",
        ]
    );
}
