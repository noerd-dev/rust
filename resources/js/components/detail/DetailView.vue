<script setup lang="ts">
import { computed, useSlots } from 'vue'
import { useScreen } from '../../composables/useScreen'
import NoerdScreen from '../NoerdScreen.vue'
import DeleteSaveBar from './DeleteSaveBar.vue'
import DetailGrid from './DetailGrid.vue'
import DetailLists from './DetailLists.vue'
import DetailPage from './DetailPage.vue'
import DetailRelations from './DetailRelations.vue'
import ModalTitle from './ModalTitle.vue'
import TabContent from './TabContent.vue'
import type { PageProps } from './types'

/**
 * The generic body of a YAML page/detail: modal title, (page) relation box and widget grid
 * with the embedded detail, the tab content with its slots, the embedded
 * lists and the delete/save bar. Custom views pass their extra markup through
 * the slots of TabContent (`tab{n}`,
 * `prependTab{n}`, `blockActions`, default) plus `header`, `titleActions`
 * and `footer`.
 */
const screen = useScreen()
const slots = useSlots()
const props = computed(() => screen.props.value as PageProps)
const page = computed(() => props.value.page)

// Slots handed on to the tab content (everything except the chrome slots).
const chromeSlots = new Set(['header', 'titleActions', 'footer', 'title'])
const tabSlots = computed(() => Object.keys(slots).filter((name) => !chromeSlots.has(name)))
</script>

<template>
    <DetailPage>
        <template #header>
            <slot name="header">
                <ModalTitle>
                    <slot name="title">{{ page.modalTitle }}</slot>
                    <template v-if="slots.titleActions" #actions><slot name="titleActions" /></template>
                </ModalTitle>
            </slot>
        </template>

        <DetailRelations v-if="!props.isDetail" />

        <DetailGrid>
            <TabContent v-if="props.form">
                <template v-for="name in tabSlots" :key="name" #[name]><slot :name="name" /></template>
            </TabContent>
            <template v-else>
                <template v-for="name in tabSlots" :key="name"><slot :name="name" /></template>
            </template>

            <NoerdScreen
                v-if="props.embeddedDetail"
                key="embedded-detail"
                :payload="props.embeddedDetail"
            />
        </DetailGrid>

        <DetailLists />

        <template #footer>
            <slot name="footer">
                <DeleteSaveBar />
            </slot>
        </template>
    </DetailPage>
</template>
