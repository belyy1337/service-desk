import React, { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke } from '@tauri-apps/api/core'
import '@picocss/pico/css/pico.min.css'
import './style.css'

const statuses = { new: 'Новая', work: 'В работе', review: 'На проверке', closed: 'Закрыта', rejected: 'Отклонена' }
const priorities = { low: 'Низкий', normal: 'Обычный', high: 'Высокий' }
const roles = { requester: 'Заявитель', agent: 'Исполнитель', admin: 'Администратор' }
const actions = { work: 'Взять в работу', review: 'На проверку', closed: 'Закрыть', rejected: 'Отклонить' }
const date = value => new Date(value.replace(' ', 'T') + 'Z').toLocaleString('ru-RU', {
  day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit'
})
const number = id => '№' + String(id).padStart(3, '0')
const values = event => Object.fromEntries(new FormData(event.currentTarget))
const size = bytes => bytes < 1024 ? bytes + ' Б' : (bytes / 1024).toFixed(1) + ' КБ'

function Status({ value }) {
  return <span className="status"><i className={'dot ' + value} />{statuses[value]}</span>
}

function Choices({ choices }) {
  return Object.entries(choices).map(([key, label]) => <option key={key} value={key}>{label}</option>)
}

function Auth({ setup, busy, run, enter }) {
  const [signup, setSignup] = useState(false)
  const create = setup || signup
  return <main className="entry">
    <section className="entry-intro">
      <div className="wordmark"><span className="mark" aria-hidden="true">≡</span>Service Desk</div>
      <h1>Заявки внутренней поддержки</h1>
      <ol className="route">
        {Object.keys(statuses).slice(0, 3).map(key => <li key={key}><Status value={key} /></li>)}
        <li className="route-end"><Status value="closed" /><span>или</span><Status value="rejected" /></li>
      </ol>
    </section>
    <section className="entry-form">
      <h2>{setup ? 'Первый запуск' : create ? 'Регистрация' : 'Вход'}</h2>
      {setup && <p className="muted">Создайте учётную запись администратора.</p>}
      <form key={String(create)} onSubmit={event => {
        event.preventDefault()
        const { name, login, password, demo } = values(event)
        run(async () => enter(await (create
          ? invoke('register', { name, login, password, demo: demo === 'on' })
          : invoke('login', { login, password }))))
      }}>
        {create && <label>Имя<input name="name" autoComplete="name" required maxLength={80} /></label>}
        <label>Логин<input name="login" autoComplete="username" required maxLength={32}
          title={create ? 'Латинские буквы, цифры, дефис или подчёркивание' : undefined}
          pattern={create ? '[A-Za-z0-9_\\-]{3,32}' : undefined} /></label>
        <label>Пароль<input name="password" type="password" autoComplete={create ? 'new-password' : 'current-password'}
          required minLength={create ? 8 : undefined} maxLength={128} /></label>
        {setup && <label className="demo"><input name="demo" type="checkbox" defaultChecked /> Добавить три учебные заявки</label>}
        <button disabled={busy}>{create ? 'Создать аккаунт' : 'Войти'}</button>
      </form>
      {!setup && <button className="link" disabled={busy} onClick={() => setSignup(!signup)}>
        {signup ? 'У меня есть аккаунт' : 'Зарегистрироваться'}
      </button>}
    </section>
  </main>
}

function Queue({ items, open, create, filter, setFilter }) {
  const { status, query } = filter
  const term = query.trim().toLocaleLowerCase('ru')
  const rows = items.filter(ticket => (!status || ticket.status === status)
    && [number(ticket.id), String(ticket.id), ticket.subject, ticket.category_name, ticket.assignee_name]
      .some(value => value.toLocaleLowerCase('ru').includes(term)))
  return <>
    <header className="page-heading">
      <h1>Журнал заявок</h1>
      <button onClick={create}>＋ Новая заявка</button>
    </header>
    <div className="filters" aria-label="Фильтр по статусу">
      {[['', 'Все'], ...Object.entries(statuses)].map(([key, label]) =>
        <button type="button" className="filter" key={key} onClick={() => setFilter({ status: key, query })}
          aria-pressed={status === key}>{key && <i className={'dot ' + key} />}{label}
          <span>{key ? items.filter(item => item.status === key).length : items.length}</span>
        </button>
      )}
    </div>
    <section className="panel queue">
      <div className="queue-tools">
        <input type="search" aria-label="Поиск заявок" placeholder="Номер, тема, категория"
          value={query} onChange={event => setFilter({ status, query: event.target.value })} />
        <small>Найдено: {rows.length}</small>
      </div>
      {rows.length > 0 ? <div className="table-scroll"><table>
        <thead><tr><th>Номер</th><th>Тема</th><th>Статус</th><th>Приоритет</th><th>Исполнитель</th><th>Обновлена</th></tr></thead>
        <tbody>{rows.map(ticket => <tr key={ticket.id}>
          <td className="ticket-number">{number(ticket.id)}</td>
          <td><button className="ticket-link" onClick={() => open(ticket.id)}>{ticket.subject}</button>
            <small className="category">{ticket.category_name}</small></td>
          <td><Status value={ticket.status} /></td>
          <td className={ticket.priority === 'high' ? 'high' : ''}>{priorities[ticket.priority]}</td>
          <td>{ticket.assignee_name || '—'}</td><td className="muted nowrap">{date(ticket.updated)}</td>
        </tr>)}</tbody>
      </table></div> : <p className="empty">{items.length ? 'По этому фильтру заявок нет' : 'В журнале пока нет заявок'}</p>}
    </section>
  </>
}

function TicketForm({ ticket, categories, save, cancel, busy }) {
  const available = categories.filter(category => category.active || category.id === ticket?.category)
  return <>
    <header className="page-heading"><h1>{ticket ? 'Редактирование ' + number(ticket.id) : 'Новая заявка'}</h1></header>
    <form className="panel form-panel" onSubmit={event => {
      event.preventDefault()
      const fields = values(event)
      save({ ...fields, category: Number(fields.category) })
    }}>
      <label>Тема<input name="subject" required maxLength={120} defaultValue={ticket?.subject} /></label>
      <label>Описание<textarea name="description" rows={6} required maxLength={4000} defaultValue={ticket?.description} /></label>
      <div className="pair">
        <label>Категория<select name="category" required defaultValue={ticket?.category ?? ''}>
          <option value="" disabled>Выберите категорию</option>
          {available.map(c => <option key={c.id} value={c.id}>{c.name}{!c.active && ' (архив)'}</option>)}
        </select></label>
        <label>Приоритет<select name="priority" defaultValue={ticket?.priority ?? 'normal'}>
          <Choices choices={priorities} />
        </select></label>
      </div>
      {available.length === 0 && <p className="muted">Попросите администратора добавить категорию.</p>}
      <div className="buttons"><button disabled={busy || !available.length}>Сохранить</button>
        <button type="button" className="secondary outline" onClick={cancel} disabled={busy}>Отмена</button></div>
    </form>
  </>
}

function Events({ events }) {
  return events.length ? <ol className="events">{events.map((item, index) => <li key={index}>
    <div>{item.event}</div><small>{item.actor} · {date(item.time)}</small>
  </li>)}</ol> : <p className="muted">Записей пока нет</p>
}

function Detail({ detail, actor, edit, mutate, back, busy }) {
  const { ticket, history, attachments, assignees, next, upload, take } = detail
  const stage = ['new', 'work', 'review', ['closed', 'rejected']]
  const position = stage.findIndex(step => [].concat(step).includes(ticket.status))
  return <>
    <button className="link back" onClick={back} disabled={busy}>← Журнал заявок</button>
    <header className="page-heading detail-heading">
      <div><small className="ticket-number">Заявка {number(ticket.id)}</small><h1>{ticket.subject}</h1></div>
      {detail.edit && <button className="secondary outline" onClick={edit} disabled={busy}>Редактировать</button>}
    </header>
    <div className="panel workflow">
      <ol className="steps" aria-label="Этапы заявки">
        {stage.map((step, index) => <li key={index} data-current={position === index}
          data-past={position > index} aria-current={position === index ? 'step' : undefined}>
          <i className={'dot ' + (index === position ? ticket.status : '')} />
          {index === 3 ? (position === 3 ? statuses[ticket.status] : 'Решение') : statuses[step]}
        </li>)}
      </ol>
      {(take || next.length > 0) && <div className="buttons">
        {take && <button disabled={busy} onClick={() => mutate('assign', { id: ticket.id, assignee: actor.id })}>Взять в работу</button>}
        {next.map(status => <button key={status} className={status === 'rejected' ? 'secondary outline' : undefined}
          disabled={busy} onClick={() => mutate('change_status', { id: ticket.id, status })}>{actions[status]}</button>)}
      </div>}
    </div>
    <div className="detail-grid">
      <section className="panel block">
        <h2>Описание</h2><p className="description">{ticket.description}</p>
        <dl className="facts">
          <div><dt>Заявитель</dt><dd>{ticket.author_name}</dd></div>
          <div><dt>Категория</dt><dd>{ticket.category_name}</dd></div>
          <div><dt>Приоритет</dt><dd>{priorities[ticket.priority]}</dd></div>
          <div><dt>Исполнитель</dt><dd>{ticket.assignee_name || 'Не назначен'}</dd></div>
        </dl>
        {assignees.length > 0 && <form className="inline-form" key={String(ticket.assignee)} onSubmit={event => {
          event.preventDefault()
          const { assignee } = values(event)
          mutate('assign', { id: ticket.id, assignee: assignee ? Number(assignee) : null })
        }}>
          <label>Назначить исполнителя<select name="assignee" defaultValue={ticket.assignee ?? ''} required={ticket.status !== 'new'}>
            <option value="" disabled={ticket.status !== 'new'}>Не назначен</option>
            {assignees.map(([id, name]) => <option value={id} key={id}>{name}</option>)}
          </select></label>
          <button className="secondary outline" disabled={busy}>Сохранить</button>
        </form>}
      </section>
      <section className="panel block">
        <h2>Вложения <small>{attachments.length}</small></h2>
        {attachments.length === 0 && <p className="muted">Файлов пока нет</p>}
        <ul className="attachments">{attachments.map(file => <li key={file.id}>
          <button className="link" disabled={busy} onClick={() => mutate('download', { fileId: file.id })}>{file.name}</button>
          <small>{size(file.size)}</small>
        </li>)}</ul>
        {upload && <><button className="secondary outline" disabled={busy}
          onClick={() => mutate('upload', { id: ticket.id })}>Добавить файл</button>
          <small className="hint">PNG, JPEG, PDF или TXT, до 10 МБ</small></>}
      </section>
    </div>
    <section className="panel block"><h2>История заявки</h2><Events events={history} /></section>
  </>
}

function CategoryEditor({ category, mutate, busy }) {
  return <form className="edit-row" onSubmit={event => {
    event.preventDefault()
    const { name, active } = values(event)
    const form = event.currentTarget
    mutate('save_category', { id: category?.id ?? null, name, active: active === 'on' },
      !category ? () => form.reset() : undefined)
  }}>
    <input name="name" aria-label={category ? 'Название категории' : 'Новая категория'} required maxLength={60}
      defaultValue={category?.name} placeholder="Новая категория" />
    <label className="check"><input name="active" type="checkbox" defaultChecked={category?.active ?? true} /> Активна</label>
    <button className="secondary outline" disabled={busy}>{category ? 'Сохранить' : 'Добавить'}</button>
  </form>
}

function Admin({ section, data, categories, user, mutate, busy }) {
  return <>
    <header className="page-heading"><h1>{{ users: 'Пользователи', categories: 'Категории', audit: 'Журнал действий' }[section]}</h1></header>
    <section className="panel block">
      {section === 'users' && data.users.map(entry => <form key={[entry.id, entry.role, entry.active].join('-')} className="edit-row user-row"
        onSubmit={event => {
          event.preventDefault()
          const { role, active } = values(event)
          mutate('save_user', { id: entry.id, role, active: active === 'on' })
        }}>
        <div>{entry.name}<small className="hint">{entry.login}{entry.id === user.id && ' · ваш аккаунт'}</small></div>
        <select name="role" aria-label={'Роль: ' + entry.name} defaultValue={entry.role} disabled={entry.id === user.id}>
          <Choices choices={roles} />
        </select>
        <label className="check"><input name="active" type="checkbox" disabled={entry.id === user.id}
          defaultChecked={entry.active} /> Активен</label>
        <button className="secondary outline" disabled={busy || entry.id === user.id}>Сохранить</button>
      </form>)}
      {section === 'categories' && <>
        <CategoryEditor mutate={mutate} busy={busy} />
        {categories.map(category => <CategoryEditor key={[category.id, category.name, category.active].join('-')}
          category={category} mutate={mutate} busy={busy} />)}
      </>}
      {section === 'audit' && <><p className="muted">Последние 300 записей</p><Events events={data.audit} /></>}
    </section>
  </>
}

function Profile({ user, telegram, run, setUser, refresh, setNotice, busy }) {
  return <>
    <header className="page-heading"><h1>Профиль</h1></header>
    <section className="panel form-panel">
      <h2>Telegram</h2>
      <p className="muted">Откройте личный чат с ботом поддержки и нажмите «Старт». Администратор может найти ваш Chat ID в поле <code>message.chat.id</code> метода <code>getUpdates</code> Bot API.</p>
      <form onSubmit={event => {
        event.preventDefault()
        const { chat } = values(event)
        run(async () => {
          setUser(await invoke('set_chat', { chat }))
          setNotice('Chat ID сохранён')
        })
      }}>
        <label>Chat ID<input name="chat" inputMode="numeric" pattern="[0-9]*" maxLength={19}
          defaultValue={user.chat} placeholder="Числовой ID личного чата" /></label>
        <div className="buttons"><button disabled={busy}>Сохранить</button>
          <button type="button" className="secondary outline" disabled={busy || !user.chat}
            onClick={() => run(async () => {
              await invoke('test_bot')
              setNotice('Тестовое сообщение отправлено')
            })}>Проверить отправку</button></div>
      </form>
    </section>
    {user.role === 'admin' && <section className="panel form-panel">
      <h2>Бот поддержки</h2>
      <p className="muted">{telegram ? 'Токен сохранён. Можно заменить его или отключить бота.' : 'Создайте бота через @BotFather и вставьте токен.'}</p>
      <form onSubmit={event => {
        event.preventDefault()
        const form = event.currentTarget
        const { token } = values(event)
        run(async () => {
          await invoke('save_bot', { token })
          form.reset()
          await refresh()
          setNotice('Токен сохранён')
        })
      }}>
        <label>Токен бота<input name="token" type="password" autoComplete="off" maxLength={128} required /></label>
        <div className="buttons"><button disabled={busy}>Сохранить токен</button>
          {telegram && <button type="button" className="secondary outline" disabled={busy}
            onClick={() => run(async () => {
              await invoke('save_bot', { token: '' })
              await refresh()
              setNotice('Бот отключён')
            })}>Отключить бота</button>}</div>
      </form>
    </section>}
  </>
}

function App() {
  const [setup, setSetup] = useState(null)
  const [user, setUser] = useState(null)
  const [section, setSection] = useState('queue')
  const [items, setItems] = useState([])
  const [categories, setCategories] = useState([])
  const [detail, setDetail] = useState(null)
  const [admin, setAdmin] = useState(null)
  const [filter, setFilter] = useState({ status: '', query: '' })
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')

  async function run(task) {
    setBusy(true)
    setError('')
    setNotice('')
    try {
      await task()
    } catch (reason) {
      setError(typeof reason === 'string' ? reason : 'Не удалось выполнить операцию')
    } finally {
      setBusy(false)
    }
  }

  useEffect(() => { run(async () => setSetup(await invoke('needs_setup'))) }, [])

  async function refresh(actor = user) {
    const [tickets, catalog, data] = await Promise.all([
      invoke('tickets'), invoke('categories'), actor.role === 'admin' ? invoke('admin_data') : null
    ])
    setItems(tickets)
    setCategories(catalog)
    setAdmin(data)
  }

  async function enter(actor) {
    setSetup(false)
    setSection('queue')
    setFilter({ status: '', query: '' })
    setDetail(null)
    setUser(actor)
    await refresh(actor)
  }

  async function open(id) {
    setDetail(await invoke('detail', { id }))
    setSection('detail')
  }

  const queue = () => { setSection('queue'); setError(''); setNotice('') }
  const alert = error ? <div className="feedback error" role="alert">{error}</div>
    : notice ? <div className="feedback" role="status">{notice}</div> : null

  if (!user) return <>{alert}{setup !== null
    ? <Auth setup={setup} run={run} enter={enter} busy={busy} />
    : <main className="loading">{busy ? 'Загрузка…' : <button onClick={() =>
      run(async () => setSetup(await invoke('needs_setup')))}>Повторить подключение</button>}</main>}</>

  const nav = { queue: 'Заявки', ...(user.role === 'admin' ? {
    users: 'Пользователи', categories: 'Категории', audit: 'Журнал действий'
  } : {}), profile: 'Профиль' }
  const current = ['new', 'detail', 'edit'].includes(section) ? 'queue' : section

  return <div className="shell">
    <aside className="sidebar">
      <div className="wordmark"><span className="mark" aria-hidden="true">≡</span>Service Desk</div>
      <nav aria-label="Разделы">{Object.entries(nav).map(([key, label]) =>
        <button key={key} className="nav-item" disabled={busy} aria-current={current === key ? 'page' : undefined}
          onClick={() => run(async () => { if (key !== 'profile') await refresh(); setSection(key) })}>{label}</button>
      )}</nav>
      <div className="identity"><strong>{user.name}</strong><small>{roles[user.role]}</small>
        <button className="link" disabled={busy} onClick={() => run(async () => {
          await invoke('logout')
          setUser(null)
        })}>Выйти</button></div>
    </aside>
    <main className="workspace">
      {alert}
      {section === 'queue' && <Queue items={items} filter={filter} setFilter={setFilter}
        open={id => run(() => open(id))} create={() => { setSection('new'); setError(''); setNotice('') }} />}
      {['new', 'edit'].includes(section) && <TicketForm ticket={section === 'edit' ? detail.ticket : null}
        categories={categories} busy={busy} cancel={() => section === 'edit' ? setSection('detail') : queue()}
        save={form => run(async () => {
          const id = await invoke('save_ticket', { id: section === 'edit' ? detail.ticket.id : null, form })
          await refresh()
          await open(id)
          setNotice('Заявка сохранена')
        })} />}
      {section === 'detail' && <Detail detail={detail} actor={user} edit={() => setSection('edit')} back={queue} busy={busy}
        mutate={(command, args) => run(async () => {
          const warning = await invoke(command, args)
          if (command !== 'download') {
            await refresh()
            await open(detail.ticket.id)
          }
          if (warning) setNotice('Изменения сохранены. ' + warning)
        })} />}
      {section === 'profile' && <Profile user={user} telegram={admin?.telegram} refresh={refresh}
        setUser={setUser} run={run} setNotice={setNotice} busy={busy} />}
      {['users', 'categories', 'audit'].includes(section) && admin &&
        <Admin section={section} data={admin} user={user} categories={categories} busy={busy}
          mutate={(command, args, after) => run(async () => {
            await invoke(command, args)
            after?.()
            await refresh()
            setNotice('Изменения сохранены')
          })} />}
    </main>
  </div>
}

createRoot(document.getElementById('root')).render(<App />)
