<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { useModel } from '../composables/useModel'
import { __ } from '../runtime/i18n'
import DetailView from '../components/detail/DetailView.vue'
import NoerdScreen from '../components/NoerdScreen.vue'
import InputLabel from '../components/ui/InputLabel.vue'
import TextInput from '../components/ui/TextInput.vue'
import DeleteSaveBar from '../components/detail/DeleteSaveBar.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import TabContent from '../components/detail/TabContent.vue'
import DetailPage from '../components/detail/DetailPage.vue'

/**
 * noerd::setup-collection-detail: an entry of a setup collection — its form
 * comes from the collection definition, the header carries the language
 * switcher and the body the sort order.
 */
const screen = useScreen()
const sort = useModel('detailData.sort')
const hasLayout = computed(() => !!screen.state.collectionLayout)
const title = computed(() => (screen.state.pageLayout?.title as string | undefined) ?? __('Entry'))
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>
                {{ title }}
                <template #actions>
                    <NoerdScreen name="noerd::setup-language-switcher" />
                </template>
            </ModalTitle>
        </template>

        <template v-if="hasLayout">
            <div class="flex">
                <div class="my-6 ml-auto flex items-center space-x-2">
                    <InputLabel for="sort" :value="__('Sort Order')" class="pb-0" />
                    <TextInput id="sort" v-model="sort" type="number" min="0" step="1" class="mt-0 w-16" />
                </div>
            </div>

            <TabContent />
        </template>
        <div v-else class="py-8 text-center">
            <p class="text-gray-500">{{ __('Collection not found') }}</p>
        </div>

        <template #footer>
            <DeleteSaveBar :show-delete="!!screen.state.entryExists" />
        </template>
    </DetailPage>
</template>
