//! Tes edit sel (UPDATE per baris lewat primary key) memakai SQLite sementara — tanpa server.

use djie_core::{DbCell, DbConnection, DbEngine, DbSession};

fn cell(column: &str, value: Option<&str>) -> DbCell {
    DbCell { column: column.into(), value: value.map(Into::into) }
}

#[tokio::test]
async fn update_by_primary_key() {
    let dir = std::env::temp_dir().join(format!("djie-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.sqlite");
    let _ = std::fs::remove_file(&path);
    let conn = DbConnection {
        id: String::new(), label: String::new(), engine: DbEngine::Sqlite, host: String::new(), port: 0,
        username: String::new(), password: None, database: String::new(), file_path: path.to_string_lossy().into(),
        tls: false, ssh_host_id: None, color: "#000000".into(), updated_at: 0, deleted: false,
    };
    let s = DbSession::connect(conn, None).await.unwrap();
    s.run("CREATE TABLE produk (id integer primary key, nama text, stok integer)".into()).await.unwrap();
    s.run("INSERT INTO produk VALUES (1,'Kopi',10),(2,'Teh',5),(3,'Gula',NULL)".into()).await.unwrap();

    let all = || async {
        let r = s.run("SELECT id, nama, stok FROM produk ORDER BY id".into()).await.unwrap();
        r.rows.iter().map(|row| row.iter().map(|v| v.clone().unwrap_or("NULL".into())).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join(";")
    };

    // Ubah dua kolom satu baris; baris lain tidak tersentuh
    let sql = s.update_sql("main".into(), "produk".into(), vec![cell("nama", Some("Kopi Gayo")), cell("stok", Some("42"))], vec![cell("id", Some("1"))]);
    assert_eq!(s.run(sql).await.unwrap().affected, Some(1));
    assert_eq!(all().await, "1|Kopi Gayo|42;2|Teh|5;3|Gula|NULL");

    // NULL & tanda kutip: nilai tidak bisa membobol query
    let sql = s.update_sql("main".into(), "produk".into(), vec![cell("nama", Some("x' WHERE 1=1; --")), cell("stok", None)], vec![cell("id", Some("2"))]);
    assert_eq!(s.run(sql).await.unwrap().affected, Some(1));
    assert_eq!(all().await, "1|Kopi Gayo|42;2|x' WHERE 1=1; --|NULL;3|Gula|NULL");

    // Kunci yang tidak ada → 0 baris (app menganggapnya gagal)
    let sql = s.update_sql("main".into(), "produk".into(), vec![cell("nama", Some("?"))], vec![cell("id", Some("99"))]);
    assert_eq!(s.run(sql).await.unwrap().affected, Some(0));
}
