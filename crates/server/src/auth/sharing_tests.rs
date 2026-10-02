use super::*;

#[tokio::test]
async fn ordinary_account_sharing_is_session_scoped_and_requires_same_origin() {
    let fixture = Fixture::new(false);
    let conn = fixture.conn();
    conn.execute_batch("UPDATE auth_accounts SET is_admin=0;
        INSERT INTO users(id) VALUES ('recipient');
        INSERT INTO auth_accounts(user_id,username,password_hash) VALUES ('recipient','Recipient','unused');
        INSERT INTO foods(id,user_id,source,name) VALUES ('stock','legacy','custom','Stock');").unwrap();
    let body = serde_json::json!({"food_ids":["stock"],"recipient_ids":["recipient"],"user_id":"recipient"});
    for path in ["/api/v1/sharing", "/api/v1/sharing/recipients"] {
        assert_eq!(
            fixture
                .request(
                    if path.ends_with("recipients") {
                        "GET"
                    } else {
                        "POST"
                    },
                    path,
                    None,
                    Some(ORIGIN),
                    body.clone()
                )
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let (cookie, _) = fixture.login().await;
    let directory = fixture
        .request(
            "GET",
            "/api/v1/sharing/recipients",
            Some(&cookie),
            None,
            serde_json::Value::Null,
        )
        .await;
    assert_eq!(directory.status(), StatusCode::OK);
    assert_eq!(
        json(directory).await,
        serde_json::json!([{ "id":"recipient", "username":"Recipient" }])
    );
    for origin in [None, Some("https://foreign.test")] {
        assert_eq!(
            fixture
                .request(
                    "POST",
                    "/api/v1/sharing",
                    Some(&cookie),
                    origin,
                    body.clone()
                )
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let response = fixture
        .request(
            "POST",
            "/api/v1/sharing",
            Some(&cookie),
            Some(ORIGIN),
            body.clone(),
        )
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let result = json(response).await;
    assert_eq!(result[0]["copied"].as_array().unwrap().len(), 1);
    assert_eq!(
        conn.query_row(
            "SELECT user_id FROM foods WHERE id=?1",
            [result[0]["copied"][0]["id"].as_str().unwrap()],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "recipient"
    );
    conn.execute(
        "UPDATE auth_accounts SET disabled=1 WHERE user_id='recipient'",
        [],
    )
    .unwrap();
    assert_eq!(
        fixture
            .request("POST", "/api/v1/sharing", Some(&cookie), Some(ORIGIN), body)
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn temporary_password_session_cannot_browse_recipients_or_share() {
    let fixture = Fixture::new(true);
    let (cookie, _) = fixture.login().await;
    assert_eq!(
        fixture
            .request(
                "GET",
                "/api/v1/sharing/recipients",
                Some(&cookie),
                None,
                serde_json::Value::Null
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fixture
            .request(
                "POST",
                "/api/v1/sharing",
                Some(&cookie),
                Some(ORIGIN),
                serde_json::json!({"food_ids":["stock"],"recipient_ids":["recipient"]})
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
}
