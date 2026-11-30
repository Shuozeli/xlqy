use xlqy_testkit::{
    at_start, every, logical_ms, logical_secs, scenario, Category, FixtureProvenance, FixtureSpec,
    TestCommand, TestLayer, WorldPos,
};

fn main() {
    let plan = scenario("movement/run-frame-selection")
        .category(Category::Movement)
        .layer(TestLayer::RealE2e)
        .fixture(FixtureSpec::new(
            "fresh-runner",
            FixtureProvenance::TestServerSeed,
        ))
        .observe(every(logical_ms(10)).during(logical_secs(2)))
        .when(
            "walk",
            at_start(),
            TestCommand::WalkTo(WorldPos::new(8_800, 7_500)),
        )
        .build()
        .expect("movement example must be a valid compile-only plan");

    print!("{plan}");
}
