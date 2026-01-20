//! Transaction情報をtask_localで管理するモジュール

use std::cell::RefCell;

thread_local! {
    static TRANSACTION_NAME: RefCell<Option<String>> = RefCell::new(None);
    static TRANSACTION_TYPE: RefCell<Option<String>> = RefCell::new(None);
}

/// transaction.nameを設定
pub fn set_transaction_name(name: String) {
    TRANSACTION_NAME.with(|cell| {
        *cell.borrow_mut() = Some(name);
    });
}

/// transaction.typeを設定
pub fn set_transaction_type(type_: String) {
    TRANSACTION_TYPE.with(|cell| {
        *cell.borrow_mut() = Some(type_);
    });
}

/// transaction.nameを取得
pub fn get_transaction_name() -> Option<String> {
    TRANSACTION_NAME.with(|cell| {
        cell.borrow().clone()
    })
}

/// transaction.typeを取得
pub fn get_transaction_type() -> Option<String> {
    TRANSACTION_TYPE.with(|cell| {
        cell.borrow().clone()
    })
}

/// transaction情報をクリア
pub fn clear_transaction() {
    TRANSACTION_NAME.with(|cell| {
        *cell.borrow_mut() = None;
    });
    TRANSACTION_TYPE.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

