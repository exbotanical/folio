import { PiniaColada } from '@pinia/colada'
import { createPinia } from 'pinia'
import { createApp } from 'vue'

import '../styles/index'

import { configureClient } from '../api/client'

import ManagerApp from './ManagerApp.vue'
import { createManagerRouter } from './router'

configureClient()
createApp(ManagerApp)
  .use(createPinia())
  .use(PiniaColada)
  .use(createManagerRouter())
  .mount('#app')
